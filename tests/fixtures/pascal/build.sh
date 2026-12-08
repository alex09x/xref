#!/bin/sh
# XRef - rebuild shapes.x86_64.elf from shapes.pas on x86-64 Linux with Free Pascal 3.2.2
# Copyright (c) 2026 Alexander Panasenko
# Contact: alex@prod.codes
# Author: https://prod.codes/about/
# Project: https://github.com/alex09x/xref
# SPDX-License-Identifier: MIT OR Apache-2.0
#
# The compiler and RTL are the Ubuntu 24.04 packages fp-compiler-3.2.2 and fp-units-rtl-3.2.2
# (3.2.2+dfsg-32); FPC_ROOT names their fpc/3.2.2 directory when they are unpacked elsewhere.
# The build runs in /tmp/pascal, the directory DW_AT_comp_dir records.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
fpc=${FPC_ROOT:-/usr/lib/x86_64-linux-gnu/fpc/3.2.2}
units=$fpc/units/x86_64-linux
mkdir -p /tmp/pascal
cp "$here/shapes.pas" /tmp/pascal/
cd /tmp/pascal
"$fpc/ppcx64" -n -Fu"$units/rtl" -Fu"$units/rtl-objpas" -O2 -gw3 -FE. shapes.pas
# Without .symtab, as a binary stripped of its symbol table: names come from DWARF only.
objcopy --strip-all --keep-section='.debug_*' shapes "$here/shapes.x86_64.elf"
