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

# Listing.dll and Fixed.dll: constant fields, ??, nested try and switch (#505, #506, #516, #518, #519).
# Proxies.exe and Fields.exe: stubs behind a jump, a delegate bound by its token, and fields that
# getters only look into (#514, #515, #507). BaseCalls.dll and AsyncTry.dll: calls of a base class and
# awaits in a try (#502, #503, #504, #517). Stubbed.dll and Slots.dll: the methods that calls reach
# through a slot (#508 to #513). Reals.dll: comparisons of numbers in floating point (#534). A deterministic
# build has the same bytes each time.
work=$(mktemp -d)
cd "$work"
for name in Listing BaseCalls AsyncTry Stubbed Slots Reals; do
    cp "$here/$name.cs" .
    library=-target:library
    case $name in BaseCalls | AsyncTry) library= ;; esac
    csc -nologo -optimize+ -deterministic $library -out:$name.dll "$name.cs"
    cp $name.dll "$here/"
done
cp "$here/Fixed.il" "$here/Proxies.il" "$here/Fields.cs" .
ilasm -quiet -dll -output:Fixed.dll Fixed.il >/dev/null
ilasm -quiet -output:Proxies.exe Proxies.il >/dev/null
csc -nologo -optimize+ -deterministic -out:Fields.exe Fields.cs
cp Fixed.dll Proxies.exe Fields.exe "$here/"
cd /
rm -r "$work"
