#!/bin/sh
# XRef - rebuild the .NET fixture Greeter, a framework-dependent single-file apphost for osx-arm64 (#411)
# Copyright (c) 2026 Alexander Panasenko
# Contact: alex@prod.codes
# Author: https://prod.codes/about/
# Project: https://github.com/alex09x/xref
# SPDX-License-Identifier: MIT OR Apache-2.0
#
# Published with the .NET 7 SDK (7.0.317) in a work directory under the system temp directory,
# with source paths mapped to /src. The apphost is a Mach-O whose bundle holds Greeter.dll,
# Greeter.deps.json and Greeter.runtimeconfig.json stored as is. The tests read the file and
# never run it.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
export PATH="/usr/local/share/dotnet:$PATH"
export DOTNET_CLI_TELEMETRY_OPTOUT=1
work="${TMPDIR:-/tmp}/xref-dotnet-greeter"
rm -rf "$work"
mkdir -p "$work"
cp "$here/Greeter.cs" "$here/Greeter.csproj" "$work/"
(cd "$work" && dotnet publish -c Release -nologo -v quiet -o out)
cp "$work/out/Greeter" "$here/"
