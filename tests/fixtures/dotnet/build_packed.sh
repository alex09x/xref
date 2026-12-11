#!/bin/sh
# XRef - rebuild the .NET fixture Packed.dll, an app with its libraries in a packed container assembly (#412)
# Copyright (c) 2026 Alexander Panasenko
# Contact: alex@prod.codes
# Author: https://prod.codes/about/
# Project: https://github.com/alex09x/xref
# SPDX-License-Identifier: MIT OR Apache-2.0
#
# Built with the .NET 7 SDK (7.0.317) in /tmp/xref-dotnet-packed, with source paths mapped to
# /src. The libraries Lathe, Prism and Quill are compiled from PackedLibraries.cs. Lathe and Prism
# are embedded in Vault, a library with no code, under "lib." + Base64(MD5(UTF-16 name + ".x64")).
# A small C# helper Brotli-compresses Vault.dll with BrotliStream and XORs it with the key schedule
# of Vault.Serve; the result is embedded in Packed.dll as "Xref.Packed.vault". Quill is referenced
# but packed nowhere. Only Packed.dll is committed. Needs python3.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
export PATH="/usr/local/share/dotnet:$PATH"
export DOTNET_CLI_TELEMETRY_OPTOUT=1
work=/tmp/xref-dotnet-packed
rm -rf "$work"
app="$work/app"
mkdir -p "$app/libs" "$app/packed" "$work/Vault" "$work/Pack"
project() {
    # project NAME OUTPUT-TYPE EXTRA-PROPERTIES EXTRA-ITEMS
    cat <<EOP
<Project Sdk="Microsoft.NET.Sdk">
  <PropertyGroup>
    <OutputType>$2</OutputType>
    <TargetFramework>net7.0</TargetFramework>
    <AssemblyName>$1</AssemblyName>
    <Nullable>disable</Nullable>
    <ImplicitUsings>disable</ImplicitUsings>
    <Deterministic>true</Deterministic>
    <DebugType>none</DebugType>
    <PathMap>\$(MSBuildProjectDirectory)=/src</PathMap>
    $3
  </PropertyGroup>
  <ItemGroup>
    $4
  </ItemGroup>
</Project>
EOP
}
for lib in Lathe Prism Quill; do
    symbol=$(echo "$lib" | tr '[:lower:]' '[:upper:]')
    mkdir -p "$work/$lib"
    cp "$here/PackedLibraries.cs" "$work/$lib/"
    project "$lib" Library "<DefineConstants>$symbol</DefineConstants>" "" >"$work/$lib/$lib.csproj"
    (cd "$work/$lib" && dotnet build -c Release -nologo -v quiet -o out)
    cp "$work/$lib/out/$lib.dll" "$app/libs/"
done
items=""
for lib in Lathe Prism; do
    name=$(python3 -c "import base64, hashlib, sys; print('lib.' + base64.b64encode(hashlib.md5((sys.argv[1] + '.x64').encode('utf-16-le')).digest()).decode())" "$lib")
    echo "$lib $name"
    items="$items<EmbeddedResource Include=\"$app/libs/$lib.dll\" LogicalName=\"$name\" />"
done
project Vault Library "" "$items" >"$work/Vault/Vault.csproj"
(cd "$work/Vault" && dotnet build -c Release -nologo -v quiet -o out)
cat >"$work/Pack/Pack.cs" <<'EOC'
using System.IO;
using System.IO.Compression;
public static class Pack
{
    public static void Main(string[] args)
    {
        var packed = new MemoryStream();
        using (var brotli = new BrotliStream(packed, CompressionLevel.Optimal, true))
        {
            brotli.Write(File.ReadAllBytes(args[0]));
        }
        byte[] data = packed.ToArray();
        uint state = 0x1B873593;
        for (int i = 0; i < data.Length; i++)
        {
            state = state * 1103515245 + 12345;
            data[i] ^= (byte)(state >> 16);
        }
        File.WriteAllBytes(args[1], data);
    }
}
EOC
project Pack Exe "" "" >"$work/Pack/Pack.csproj"
(cd "$work/Pack" && dotnet run -c Release -- "$work/Vault/out/Vault.dll" "$app/packed/vault.bin")
cp "$here/Packed.cs" "$here/Packed.csproj" "$app/"
(cd "$app" && dotnet build -c Release -nologo -v quiet -o out)
cp "$app/out/Packed.dll" "$here/Packed.dll"
