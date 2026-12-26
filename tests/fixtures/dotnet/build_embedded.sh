#!/bin/sh
# XRef - rebuild the .NET fixture Embedded.dll, whose libraries exist only as encrypted resources (#412)
# Copyright (c) 2026 Alexander Panasenko
# Contact: alex@prod.codes
# Author: https://prod.codes/about/
# Project: https://github.com/alex09x/xref
# SPDX-License-Identifier: MIT OR Apache-2.0
#
# Built with the .NET 7 SDK (7.0.317) in /tmp/xref-dotnet-embedded, with source paths mapped to
# /src. The libraries Ledger, Weights, Routing and Spare are compiled from EmbeddedLibraries.cs; the
# first three are deflated, then encrypted (Ledger XOR-ed with the mask of MaskStream, the others
# with AES-128-CBC and the key and IV of Loader) after a method byte (1 or 2), and embedded under
# "asm." + Base64(SHA-1(UTF-16 simple name)). Only Routing references Weights. Spare is referenced
# but packed nowhere. Only Embedded.dll is committed. Needs python3 with the cryptography package.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
export PATH="/usr/local/share/dotnet:$PATH"
export DOTNET_CLI_TELEMETRY_OPTOUT=1
work=/tmp/xref-dotnet-embedded
rm -rf "$work"
app="$work/app"
mkdir -p "$app/libs" "$app/packed"
for lib in Ledger Weights Routing Spare; do
    reference=""
    if [ "$lib" = Routing ]; then
        reference="<ItemGroup><Reference Include=\"Weights\"><HintPath>$app/libs/Weights.dll</HintPath></Reference></ItemGroup>"
    fi
    symbol=$(echo "$lib" | tr '[:lower:]' '[:upper:]')
    mkdir -p "$work/$lib"
    cp "$here/EmbeddedLibraries.cs" "$work/$lib/"
    cat >"$work/$lib/$lib.csproj" <<EOF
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
  $reference
</Project>
EOF
    (cd "$work/$lib" && dotnet build -c Release -nologo -v quiet -o out)
    cp "$work/$lib/out/$lib.dll" "$app/libs/"
done
python3 - "$app" <<'PY'
import base64, hashlib, sys, zlib
from cryptography.hazmat.primitives import padding
from cryptography.hazmat.primitives.ciphers import Cipher, algorithms, modes
work = sys.argv[1]
key = bytes([0x3a, 0x91, 0x5c, 0x07, 0xe2, 0x48, 0xb6, 0x1d, 0x70, 0xc9, 0x24, 0x8f, 0x53, 0xae, 0x0b, 0x66])
iv = bytes([0x11, 0x72, 0xd4, 0x39, 0x8a, 0xef, 0x05, 0x6c, 0xb3, 0x47, 0x9e, 0x20, 0xc5, 0x7b, 0x14, 0xd8])
mask = bytes([0x5a, 0x17, 0xc3, 0x88, 0x2e, 0x61, 0xf4])
items = []
for index, (lib, method) in enumerate([("Ledger", 1), ("Routing", 2), ("Weights", 2)]):
    raw = open(f"{work}/libs/{lib}.dll", "rb").read()
    deflate = zlib.compressobj(9, zlib.DEFLATED, -15)
    packed = deflate.compress(raw) + deflate.flush()
    if method == 1:
        body = bytes(b ^ mask[i % len(mask)] for i, b in enumerate(packed))
    else:
        padder = padding.PKCS7(128).padder()
        padded = padder.update(packed) + padder.finalize()
        encryptor = Cipher(algorithms.AES(key), modes.CBC(iv)).encryptor()
        body = encryptor.update(padded) + encryptor.finalize()
    name = "asm." + base64.b64encode(hashlib.sha1(lib.encode("utf-16-le")).digest()).decode()
    open(f"{work}/packed/{index}.bin", "wb").write(bytes([method]) + body)
    items.append(f'    <EmbeddedResource Include="packed/{index}.bin" LogicalName="{name}" />')
with open(f"{work}/Packed.props", "w") as props:
    props.write("<Project>\n  <ItemGroup>\n" + "\n".join(items) + "\n  </ItemGroup>\n</Project>\n")
PY
cp "$here/Embedded.cs" "$here/Embedded.csproj" "$app/"
(cd "$app" && dotnet build -c Release -nologo -v quiet -o out)
cp "$app/out/Embedded.dll" "$here/"
