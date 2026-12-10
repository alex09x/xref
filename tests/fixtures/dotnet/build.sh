#!/bin/sh
# XRef - rebuild the .NET fixture (Shapes.dll and its portable Shapes.pdb) from Shapes.cs (#343)
# Copyright (c) 2026 Alexander Panasenko
# Contact: alex@prod.codes
# Author: https://prod.codes/about/
# Project: https://github.com/alex09x/xref
# SPDX-License-Identifier: MIT OR Apache-2.0
#
# Built with the .NET 7 SDK (7.0.317) in /tmp/xref-dotnet, with source paths mapped to /src, so
# neither file names the machine it was built on. The tests read the files and never run them.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
rm -rf /tmp/xref-dotnet
mkdir -p /tmp/xref-dotnet
cp "$here/Shapes.cs" "$here/Shapes.csproj" /tmp/xref-dotnet/
cd /tmp/xref-dotnet
DOTNET_CLI_TELEMETRY_OPTOUT=1 dotnet build -c Release -nologo -v quiet -o out
cp out/Shapes.dll out/Shapes.pdb "$here/"
