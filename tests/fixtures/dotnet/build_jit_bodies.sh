#!/bin/sh
# XRef - rebuild the .NET fixture JitBodies.dll, whose method bodies a JIT compileMethod hook swaps in (#413)
# Copyright (c) 2026 Alexander Panasenko
# Contact: alex@prod.codes
# Author: https://prod.codes/about/
# Project: https://github.com/alex09x/xref
# SPDX-License-Identifier: MIT OR Apache-2.0
#
# Built with the .NET 7 SDK (7.0.317) in /tmp/xref-dotnet-jit-bodies, with source paths mapped to
# /src. JitBodies.cs is compiled with a 4096-byte placeholder for the resource code.bin; a small
# reader (System.Reflection.Metadata) prints the file offset of that resource and the RVA, file
# offset and size of every method body. The Python below reads each protected body's header, puts
# the table of the protected bodies (count, then the RVA of the stub's IL code, the code size and
# the real code of each) encrypted with AES-CBC (openssl) under Loader.Key's key over the
# placeholder (length, IV, ciphertext), and replaces the code of each protected method and of
# Ledger.Spare with a stub returning the default value, keeping the method's header. Only
# JitBodies.dll is committed.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
export PATH="/usr/local/share/dotnet:$PATH"
export DOTNET_CLI_TELEMETRY_OPTOUT=1
work=/tmp/xref-dotnet-jit-bodies
rm -rf "$work"
mkdir -p "$work/lib" "$work/reader"
cp "$here/JitBodies.cs" "$here/JitBodies.csproj" "$work/lib/"
python3 -c "import sys; open(sys.argv[1], 'wb').write(bytes(4096))" "$work/lib/code.bin"
(cd "$work/lib" && dotnet build -c Release -nologo -v quiet -o out)
cat >"$work/reader/Reader.csproj" <<'XML'
<Project Sdk="Microsoft.NET.Sdk">
  <PropertyGroup>
    <OutputType>Exe</OutputType>
    <TargetFramework>net7.0</TargetFramework>
    <ImplicitUsings>disable</ImplicitUsings>
  </PropertyGroup>
</Project>
XML
cat >"$work/reader/Reader.cs" <<'CS'
using System;
using System.IO;
using System.Reflection.Metadata;
using System.Reflection.PortableExecutable;

static class Reader
{
    static void Main(string[] args)
    {
        using var file = File.OpenRead(args[0]);
        using var pe = new PEReader(file);
        var md = pe.GetMetadataReader();
        pe.PEHeaders.TryGetDirectoryOffset(pe.PEHeaders.CorHeader.ResourcesDirectory, out int resources);
        foreach (var handle in md.ManifestResources)
        {
            var resource = md.GetManifestResource(handle);
            Console.WriteLine($"resource {md.GetString(resource.Name)} {resources + resource.Offset}");
        }
        foreach (var handle in md.MethodDefinitions)
        {
            var method = md.GetMethodDefinition(handle);
            if (method.RelativeVirtualAddress == 0) continue;
            var type = md.GetTypeDefinition(method.GetDeclaringType());
            var body = pe.GetMethodBody(method.RelativeVirtualAddress);
            int offset = pe.PEHeaders.SectionHeaders[0].PointerToRawData;
            foreach (var section in pe.PEHeaders.SectionHeaders)
                if (method.RelativeVirtualAddress >= section.VirtualAddress && method.RelativeVirtualAddress < section.VirtualAddress + section.VirtualSize)
                    offset = method.RelativeVirtualAddress - section.VirtualAddress + section.PointerToRawData;
            Console.WriteLine($"method {md.GetString(type.Name)}::{md.GetString(method.Name)} {method.RelativeVirtualAddress} {offset} {body.Size}");
        }
    }
}
CS
(cd "$work/reader" && dotnet build -c Release -nologo -v quiet -o out)
dotnet "$work/reader/out/Reader.dll" "$work/lib/out/JitBodies.dll" >"$work/layout.txt"
python3 - "$work/lib/out/JitBodies.dll" "$work/layout.txt" "$here/JitBodies.dll" <<'PY'
import struct, subprocess, sys
source, layout, target = sys.argv[1:]
data = bytearray(open(source, "rb").read())
methods, resource = {}, None
for line in open(layout):
    parts = line.split()
    if parts[0] == "resource" and parts[1] == "code.bin":
        resource = int(parts[2])
    elif parts[0] == "method":
        methods[parts[1]] = tuple(int(part) for part in parts[2:])

def header(offset):
    """The header size and code size of the body at `offset`."""
    first = data[offset]
    if first & 3 == 2:
        return 1, first >> 2
    flags = struct.unpack_from("<H", data, offset)[0]
    assert flags & 0x8 == 0, "a protected body has no exception clauses"
    return (flags >> 12) * 4, struct.unpack_from("<I", data, offset + 4)[0]

# The stub of each method: ldc.i4.0; ret, ldnull; ret or ldc.i4.0; conv.i8; ret.
stubs = {
    "Ledger::Balance": b"\x16\x2a",
    "Ledger::Account": b"\x14\x2a",
    "Ledger::Digest": b"\x16\x6a\x2a",
    "Ledger::IsLarge": b"\x16\x2a",
    "Ledger::Spread": b"\x16\x2a",
    "Invoice::Summary": b"\x14\x2a",
    "Ledger::Spare": b"\x16\x2a",
}
table = struct.pack("<i", len(stubs) - 1)
for name in stubs:
    rva, offset, _ = methods[name]
    head, size = header(offset)
    if name != "Ledger::Spare":
        code = bytes(data[offset + head:offset + head + size])
        table += struct.pack("<ii", rva + head, size) + code
key = bytes(((at * 73 + 41) ^ 0x5C) & 0xFF for at in range(16))
iv = bytes(range(0x30, 0x40))
blob = subprocess.run(["openssl", "enc", "-aes-128-cbc", "-K", key.hex(), "-iv", iv.hex()],
                      input=table, capture_output=True, check=True).stdout
assert resource is not None and struct.unpack_from("<I", data, resource)[0] == 4096
sealed = struct.pack("<i", len(blob)) + iv + blob
assert len(sealed) <= 4096 and not any(data[resource + 4:resource + 4 + 4096])
data[resource + 4:resource + 4 + len(sealed)] = sealed
for name, stub in stubs.items():
    rva, offset, _ = methods[name]
    head, size = header(offset)
    assert size >= len(stub)
    if head == 1:
        data[offset] = len(stub) << 2 | 2
    else:
        struct.pack_into("<I", data, offset + 4, len(stub))
    data[offset + head:offset + head + size] = stub + bytes(size - len(stub))
open(target, "wb").write(bytes(data))
PY
