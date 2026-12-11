#!/bin/sh
# XRef - rebuild the obfuscated .NET fixture (Obfuscated.dll) from Obfuscated.cs (#371)
# Copyright (c) 2026 Alexander Panasenko
# Contact: alex@prod.codes
# Author: https://prod.codes/about/
# Project: https://github.com/alex09x/xref
# SPDX-License-Identifier: MIT OR Apache-2.0
#
# Built with the .NET 7 SDK (7.0.317) in /tmp/xref-dotnet-obfuscated, with source paths mapped to
# /src and no PDB, so the file names no machine. The type
# KeyHolderTypeRenamedToModuleGuidInObfuscated01 is then renamed, in place in the #Strings heap, to
# a <Module>{GUID} name of the same length, as build_plain.sh does for PlainMarked.dll (#414). The
# tests read the file and never run it.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
export PATH="/usr/local/share/dotnet:$PATH"
work=/tmp/xref-dotnet-obfuscated
rm -rf "$work"
mkdir -p "$work"
cp "$here/Obfuscated.cs" "$here/Obfuscated.csproj" "$work/"
(cd "$work" && DOTNET_CLI_TELEMETRY_OPTOUT=1 dotnet build -c Release -nologo -v quiet -o out)
python3 - "$work/out/Obfuscated.dll" "$here/Obfuscated.dll" <<'PY'
import sys
source, target = sys.argv[1], sys.argv[2]
old = b"KeyHolderTypeRenamedToModuleGuidInObfuscated01"
new = b"<Module>{6B29FC40-CA47-1067-B31D-00DD010662DA}"
assert len(old) == len(new) == 46
data = open(source, "rb").read()
count = data.count(old)
if count != 1:
    sys.exit(f"the holder's name occurs {count} times, not once")
at = data.index(old)
# A whole #Strings entry: no other name ends with it, so only the type is renamed.
if data[at - 1] != 0 or data[at + len(old)] != 0:
    sys.exit("the holder's name shares its #Strings entry")
open(target, "wb").write(data[:at] + new + data[at + len(old):])
PY
