#!/bin/sh
# XRef - rebuild the .NET fixture Bodies.dll, whose method bodies are stubs its module initializer restores (#413)
# Copyright (c) 2026 Alexander Panasenko
# Contact: alex@prod.codes
# Author: https://prod.codes/about/
# Project: https://github.com/alex09x/xref
# SPDX-License-Identifier: MIT OR Apache-2.0
#
# Built with the .NET 7 SDK (7.0.317) in /tmp/xref-dotnet-bodies, with source paths mapped to /src.
# Bodies.cs is compiled with a 4096-byte placeholder for the resource bodies.bin; a small reader
# (System.Reflection.Metadata) prints the file offset of that resource and the RVA, file offset
# and size of every method body. The Python below then writes the table of the protected bodies
# (count, then RVA, size and bytes of each), encrypted with Restorer.Restore's key schedule, over
# the placeholder, and replaces each protected body and Tariff.Spare with a tiny stub returning
# the default value. Only Bodies.dll is committed.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
export PATH="/usr/local/share/dotnet:$PATH"
export DOTNET_CLI_TELEMETRY_OPTOUT=1
work=/tmp/xref-dotnet-bodies
rm -rf "$work"
mkdir -p "$work/lib" "$work/reader"
cp "$here/Bodies.cs" "$here/Bodies.csproj" "$work/lib/"
python3 -c "import sys; open(sys.argv[1], 'wb').write(bytes(4096))" "$work/lib/bodies.bin"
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
dotnet "$work/reader/out/Reader.dll" "$work/lib/out/Bodies.dll" >"$work/layout.txt"
python3 - "$work/lib/out/Bodies.dll" "$work/layout.txt" "$here/Bodies.dll" <<'PY'
import struct, sys
source, layout, target = sys.argv[1:]
data = bytearray(open(source, "rb").read())
methods, resource = {}, None
for line in open(layout):
    parts = line.split()
    if parts[0] == "resource" and parts[1] == "bodies.bin":
        resource = int(parts[2])
    elif parts[0] == "method":
        methods[parts[1]] = tuple(int(part) for part in parts[2:])
# The stub of each method: ldc.i4.0; ret, ldnull; ret or ldc.i4.0; conv.i8; ret.
stubs = {
    "Tariff::Surcharge": b"\x16\x2a",
    "Tariff::Label": b"\x14\x2a",
    "Tariff::Checksum": b"\x16\x6a\x2a",
    "Tariff::IsHeavy": b"\x16\x2a",
    "Tariff::Route": b"\x16\x2a",
    "Parcel::Describe": b"\x14\x2a",
    "Tariff::Spare": b"\x16\x2a",
}
restored = [name for name in stubs if name != "Tariff::Spare"]
table = struct.pack("<i", len(restored))
for name in restored:
    rva, offset, size = methods[name]
    table += struct.pack("<ii", rva, size) + bytes(data[offset:offset + size])
key = 0x2545F491
blob = bytearray(table)
for at in range(len(blob)):
    key = (key * 1103515245 + 12345) & 0xFFFFFFFF
    blob[at] ^= (key >> 16) & 0xFF
assert resource is not None and struct.unpack_from("<I", data, resource)[0] == 4096
assert len(blob) <= 4096 and not any(data[resource + 4:resource + 4 + 4096])
# The resource keeps its length: the decrypted padding past the table is never read.
data[resource + 4:resource + 4 + len(blob)] = blob
for name, stub in stubs.items():
    rva, offset, size = methods[name]
    assert size >= len(stub) + 1
    data[offset:offset + size] = bytes([len(stub) << 2 | 2]) + stub + bytes(size - len(stub) - 1)
open(target, "wb").write(bytes(data))
PY
