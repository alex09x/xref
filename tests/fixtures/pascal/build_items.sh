#!/bin/sh
# XRef - rebuild items.x86_64.elf from items.pas on x86-64 Linux with Free Pascal 3.2.2
# Copyright (c) 2026 Alexander Panasenko
# Contact: alex@prod.codes
# Author: https://prod.codes/about/
# Project: https://github.com/alex09x/xref
# SPDX-License-Identifier: MIT OR Apache-2.0
#
# The compiler and RTL are the Ubuntu 24.04 packages fp-compiler-3.2.2 and fp-units-rtl-3.2.2
# (3.2.2+dfsg-32); FPC_ROOT names their fpc/3.2.2 directory when they are unpacked elsewhere.
# The build runs in /tmp/pascal, the directory DW_AT_comp_dir records. items.x86_64.elf has no
# .symtab, so names come from DWARF only; items.symtab.x86_64.elf is the binary as linked, with the
# Free Pascal symbol names in .symtab as well.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
fpc=${FPC_ROOT:-/usr/lib/x86_64-linux-gnu/fpc/3.2.2}
units=$fpc/units/x86_64-linux
mkdir -p /tmp/pascal
cp "$here/items.pas" /tmp/pascal/
cd /tmp/pascal
"$fpc/ppcx64" -n -Fu"$units/rtl" -Fu"$units/rtl-objpas" -O2 -gw3 -FE. items.pas
cp items "$here/items.symtab.x86_64.elf"
objcopy --strip-all --keep-section='.debug_*' items "$here/items.x86_64.elf"
