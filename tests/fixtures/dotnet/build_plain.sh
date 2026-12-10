#!/bin/sh
# XRef - rebuild the clean .NET fixture Plain.dll with Plain.pdb, and PlainMarked.dll with one type renamed to <Module>{GUID}
# Copyright (c) 2026 Alexander Panasenko
# Contact: alex@prod.codes
# Author: https://prod.codes/about/
# Project: https://github.com/alex09x/xref
# SPDX-License-Identifier: MIT OR Apache-2.0
#
# Built with the .NET 7 SDK (7.0.317) in /tmp/xref-dotnet-plain, with source paths mapped to
# /src. PlainMarked.dll is Plain.dll with the internal type
# PlainHolderRenamedToModuleGuidOnlyInMarkedCopy renamed, in place in the #Strings heap, to a name
# of the same length an obfuscator gives; its debug directory is unchanged, so PlainMarked.pdb (a
# copy of Plain.pdb) is the PDB made for it. The tests read the files and never run them.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
export PATH="/usr/local/share/dotnet:$PATH"
export DOTNET_CLI_TELEMETRY_OPTOUT=1
work=/tmp/xref-dotnet-plain
rm -rf "$work"
mkdir -p "$work"
cp "$here/Plain.cs" "$here/Plain.csproj" "$work/"
(cd "$work" && dotnet build -c Release -nologo -v quiet -o out)
cp "$work/out/Plain.dll" "$work/out/Plain.pdb" "$here/"
cp "$work/out/Plain.pdb" "$here/PlainMarked.pdb"
python3 - "$work/out/Plain.dll" "$here/PlainMarked.dll" <<'PY'
import sys
source, target = sys.argv[1], sys.argv[2]
old = b"PlainHolderRenamedToModuleGuidOnlyInMarkedCopy"
new = b"<Module>{3F2504E0-4F89-11D3-9A0C-0305E82C3301}"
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
