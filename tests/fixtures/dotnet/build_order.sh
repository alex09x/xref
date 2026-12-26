#!/bin/sh
# XRef - rebuild the .NET fixtures Order.dll and Stack.dll (#446, #447, #448, #449)
# Copyright (c) 2026 Alexander Panasenko
# Contact: alex@prod.codes
# Author: https://prod.codes/about/
# Project: https://github.com/alex09x/xref
# SPDX-License-Identifier: MIT OR Apache-2.0
#
# Order.dll is built with the .NET 7 SDK (7.0.317) in /tmp/xref-dotnet-order, with source paths
# mapped to /src; Stack.dll is assembled with the ilasm of Mono 6.12, because C# does not leave an
# old value on the stack. The tests read the files and never run them.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
export PATH="/usr/local/share/dotnet:/Library/Frameworks/Mono.framework/Versions/Current/Commands:$PATH"
export DOTNET_CLI_TELEMETRY_OPTOUT=1
work=/tmp/xref-dotnet-order
rm -rf "$work"
mkdir -p "$work"
cp "$here/Order.cs" "$here/Order.csproj" "$here/Stack.il" "$work/"
(cd "$work" && dotnet build -c Release -nologo -v quiet -o out)
cp "$work/out/Order.dll" "$here/"
(cd "$work" && ilasm -dll -output:Stack.dll Stack.il >/dev/null)
cp "$work/Stack.dll" "$here/"
