#!/bin/sh
# XRef - rebuild the .NET fixture Protector.dll, a protector-shaped runtime with encrypted strings and libraries (#412, #414)
# Copyright (c) 2026 Alexander Panasenko
# Contact: alex@prod.codes
# Author: https://prod.codes/about/
# Project: https://github.com/alex09x/xref
# SPDX-License-Identifier: MIT OR Apache-2.0
#
# Built with the .NET 7 SDK (7.0.317) in /tmp/xref-dotnet-protector, with source paths mapped to
# /src. The libraries Abacus, Compass and Beacon are compiled from ProtectorLibraries.cs. The
# string table (an int32 byte length and UTF-16 text per entry, at the offsets Protector.cs uses)
# is XOR-ed with the key schedule of Strings.Load and embedded as "Xref.Protector.strings".
# Abacus (method byte 1: Assembly.Load) and Compass (2: a temporary file and Assembly.LoadFile)
# get their method byte, are XOR-ed with the 4-byte key of the resolver and embedded under
# "res." + Base64(MD5(UTF-16 upper-case simple name)) + ".win.x64". Beacon is referenced but
# packed nowhere. The key holder KeyHolderTypeRenamedToModuleGuidInProtector001 is then renamed,
# in place in the #Strings heap, to a <Module>{GUID} name of the same length, as
# build_obfuscated.sh does. Only Protector.dll is committed. Needs python3.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
export PATH="/usr/local/share/dotnet:$PATH"
export DOTNET_CLI_TELEMETRY_OPTOUT=1
work=/tmp/xref-dotnet-protector
rm -rf "$work"
app="$work/app"
mkdir -p "$app/libs" "$app/packed"
for lib in Abacus Compass Beacon; do
    symbol=$(echo "$lib" | tr '[:lower:]' '[:upper:]')
    mkdir -p "$work/$lib"
    cp "$here/ProtectorLibraries.cs" "$work/$lib/"
    cat >"$work/$lib/$lib.csproj" <<EOP
<Project Sdk="Microsoft.NET.Sdk">
  <PropertyGroup>
    <OutputType>Library</OutputType>
    <TargetFramework>net7.0</TargetFramework>
    <AssemblyName>$lib</AssemblyName>
    <Nullable>disable</Nullable>
    <ImplicitUsings>disable</ImplicitUsings>
    <Deterministic>true</Deterministic>
    <DebugType>none</DebugType>
    <PathMap>\$(MSBuildProjectDirectory)=/src</PathMap>
    <DefineConstants>$symbol</DefineConstants>
  </PropertyGroup>
</Project>
EOP
    (cd "$work/$lib" && dotnet build -c Release -nologo -v quiet -o out)
    cp "$work/$lib/out/$lib.dll" "$app/libs/"
done
python3 - "$app" <<'PY'
import base64, hashlib, struct, sys
work = sys.argv[1]
# The string table, at the offsets Protector.cs passes to Strings.Get.
table = [(0, "Hello from the protected app"), (60, "res."), (72, ".win"), (84, ".osx"), (96, ".linux"),
         (112, ".bsd"), (124, ".x64"), (136, ".x86"), (148, "cache"), (162, ".dll"), (174, "FREEBSD")]
blob = b""
for offset, text in table:
    assert len(blob) == offset, (offset, text)
    data = text.encode("utf-16-le")
    blob += struct.pack("<i", len(data)) + data
state, schedule = 0x2545F491, []
for _ in range(32):
    state ^= (state << 13) & 0xFFFFFFFF
    state ^= state >> 17
    state ^= (state << 5) & 0xFFFFFFFF
    schedule.append(state & 0xFF)
open(f"{work}/packed/strings.bin", "wb").write(bytes(b ^ ((schedule[i % 32] ^ i) & 0xFF) for i, b in enumerate(blob)))
items = ['    <EmbeddedResource Include="packed/strings.bin" LogicalName="Xref.Protector.strings" />']
for lib, method in [("Abacus", 1), ("Compass", 2)]:
    raw = bytes([method]) + open(f"{work}/libs/{lib}.dll", "rb").read()
    key = struct.pack("<i", struct.unpack("<i", struct.pack("<I", (len(lib) * 0x01000193 ^ 0x2C1B3C6D) & 0xFFFFFFFF))[0])
    body = bytes(b ^ key[i & 3] for i, b in enumerate(raw))
    name = "res." + base64.b64encode(hashlib.md5(lib.upper().encode("utf-16-le")).digest()).decode() + ".win.x64"
    open(f"{work}/packed/{lib}.bin", "wb").write(body)
    items.append(f'    <EmbeddedResource Include="packed/{lib}.bin" LogicalName="{name}" />')
    print(lib, name)
with open(f"{work}/Packed.props", "w") as props:
    props.write("<Project>\n  <ItemGroup>\n" + "\n".join(items) + "\n  </ItemGroup>\n</Project>\n")
PY
cp "$here/Protector.cs" "$here/Protector.csproj" "$app/"
(cd "$app" && dotnet build -c Release -nologo -v quiet -o out)
python3 - "$app/out/Protector.dll" "$here/Protector.dll" <<'PY'
import sys
source, target = sys.argv[1], sys.argv[2]
old = b"KeyHolderTypeRenamedToModuleGuidInProtector001"
new = b"<Module>{3F2504E0-4F89-11D3-9A0C-0305E82C3301}"
assert len(old) == len(new) == 46
data = open(source, "rb").read()
if data.count(old) != 1:
    sys.exit(f"the holder's name occurs {data.count(old)} times, not once")
at = data.index(old)
if data[at - 1] != 0 or data[at + len(old)] != 0:
    sys.exit("the holder's name shares its #Strings entry")
open(target, "wb").write(data[:at] + new + data[at + len(old):])
PY
