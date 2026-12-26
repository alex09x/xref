#!/bin/sh
# xref - rebuild the .NET fixtures Flow.dll, Dead.dll, Members.dll, Generated.dll, Hooked.dll and
# Placeholders.dll (#454-#456, #459-#461, #464-#466, #468, #475)
# Copyright (c) 2026 Alexander Panasenko
# Contact: alex@prod.codes
# Author: https://prod.codes/about/
# Project: https://github.com/alex09x/xref
# SPDX-License-Identifier: MIT OR Apache-2.0
#
# Built with the csc and ilasm of Mono 6.12. The tests read the files and never run them.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
export PATH="/Library/Frameworks/Mono.framework/Versions/Current/Commands:$PATH"
work=$(mktemp -d)
cd "$work"
for name in Flow Members Generated Hooked; do
    cp "$here/$name.cs" .
    # Without -deterministic equal bodies are stored once, which Members.dll is about.
    option=-deterministic
    [ $name = Members ] && option=
    csc -nologo -optimize+ -nowarn:169,649,1998 $option -out:$name.dll "$name.cs"
    cp $name.dll "$here/"
done
for name in Dead Placeholders; do
    cp "$here/$name.il" .
    ilasm -quiet -dll -output:$name.dll $name.il >/dev/null
    cp $name.dll "$here/"
done
cd /
rm -r "$work"
