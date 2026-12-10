#!/bin/sh
# XRef - rebuild the obfuscated .NET fixture (Obfuscated.dll) from Obfuscated.cs (#371)
# Copyright (c) 2026 Alexander Panasenko
# Contact: alex@prod.codes
# Author: https://prod.codes/about/
# Project: https://github.com/alex09x/xref
# SPDX-License-Identifier: MIT OR Apache-2.0
#
# Built with the .NET 7 SDK (7.0.317) in /tmp/xref-dotnet-obfuscated, with source paths mapped to
# /src and no PDB, so the file names no machine. The tests read the file and never run it.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
export PATH="/usr/local/share/dotnet:$PATH"
rm -rf /tmp/xref-dotnet-obfuscated
mkdir -p /tmp/xref-dotnet-obfuscated
cp "$here/Obfuscated.cs" "$here/Obfuscated.csproj" /tmp/xref-dotnet-obfuscated/
cd /tmp/xref-dotnet-obfuscated
DOTNET_CLI_TELEMETRY_OPTOUT=1 dotnet build -c Release -nologo -v quiet -o out
cp out/Obfuscated.dll "$here/"
