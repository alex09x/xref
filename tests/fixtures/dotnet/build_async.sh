#!/bin/sh
# XRef - rebuild the .NET fixture Async.dll, C# async methods as the compiler's state machines (#415)
# Copyright (c) 2026 Alexander Panasenko
# Contact: alex@prod.codes
# Author: https://prod.codes/about/
# Project: https://github.com/alex09x/xref
# SPDX-License-Identifier: MIT OR Apache-2.0
#
# Built with the .NET 7 SDK (7.0.317) in xref-dotnet-async under the system temp directory,
# with source paths mapped to /src and no PDB. The tests read the file and never run it.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
export PATH="/usr/local/share/dotnet:$PATH"
export DOTNET_CLI_TELEMETRY_OPTOUT=1
work="${TMPDIR:-/tmp}"
work="${work%/}/xref-dotnet-async"
rm -rf "$work"
mkdir -p "$work"
cp "$here/Async.cs" "$here/Async.csproj" "$work/"
(cd "$work" && dotnet build -c Release -nologo -v quiet -o out)
cp "$work/out/Async.dll" "$here/"
