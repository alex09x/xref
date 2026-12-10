#!/bin/sh
# XRef - rebuild the .NET fixture RuntimeMap.dll, whose delegate map is an encrypted resource (#371)
# Copyright (c) 2026 Alexander Panasenko
# Contact: alex@prod.codes
# Author: https://prod.codes/about/
# Project: https://github.com/alex09x/xref
# SPDX-License-Identifier: MIT OR Apache-2.0
#
# The resource map.bin holds metadata tokens of RuntimeMap.dll itself, so the build runs twice
# over the same source: a first build with an empty map.bin, then RuntimeMapTokens (a helper that
# reads that first dll with System.Reflection.Metadata) writes the encrypted map.bin, and a second
# build embeds it. The tokens do not move, since the source is the same. Built with the .NET 7 SDK
# (7.0.317) in /tmp/xref-dotnet-runtime-map, with source paths mapped to /src and no PDB. The
# tests read the file and never run it.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
export PATH="/usr/local/share/dotnet:$PATH"
export DOTNET_CLI_TELEMETRY_OPTOUT=1
work=/tmp/xref-dotnet-runtime-map
rm -rf "$work"
mkdir -p "$work/app" "$work/tokens"
cp "$here/RuntimeMap.cs" "$here/RuntimeMap.csproj" "$work/app/"
cp "$here/RuntimeMapTokens.cs" "$here/RuntimeMapTokens.csproj" "$work/tokens/"
: > "$work/app/map.bin"
(cd "$work/app" && dotnet build -c Release -nologo -v quiet -o out1)
(cd "$work/tokens" && dotnet run -c Release -- "$work/app/out1/RuntimeMap.dll" "$work/app/map.bin")
(cd "$work/app" && dotnet build -c Release -nologo -v quiet -o out2)
cp "$work/app/out2/RuntimeMap.dll" "$here/"
