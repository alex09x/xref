#!/bin/sh
# xref - rebuild code.x86_64.elf, queue.x86_64.elf and names.x86_64.elf with clang and lld (any host)
# Copyright (c) 2026 Alexander Panasenko
# Contact: alex@prod.codes
# Author: https://prod.codes/about/
# Project: https://github.com/alex09x/xref
# SPDX-License-Identifier: MIT OR Apache-2.0
set -eu
here=$(cd "$(dirname "$0")" && pwd)
work=$(mktemp -d)
target="-target x86_64-unknown-linux-gnu -fno-ident -fdebug-compilation-dir=/src"
# -mtune=atom opens a frame with lea, as Free Pascal does.
clang $target -O2 -fno-inline -fno-pic -mtune=atom -c "$here/code.c" -o "$work/code.o"
ld.lld -static --eh-frame-hdr --build-id=none -e 0 "$work/code.o" -o "$here/code.x86_64.elf"
clang $target -O2 -fno-inline -fno-pic -c "$here/queue.c" -o "$work/queue.o"
ld.lld -static --eh-frame-hdr --build-id=none -e 0 "$work/queue.o" -o "$here/queue.x86_64.elf"
clang $target -O1 -g -fno-inline -fno-exceptions -fdebug-prefix-map="$here"=/src -c "$here/names.cpp" -o "$work/names.o"
ld.lld -static --eh-frame-hdr --build-id=none -e 0 "$work/names.o" -o "$work/names.elf"
# No symbol table: the names come from DWARF.
llvm-objcopy --strip-all --keep-section='.debug_*' "$work/names.elf" "$here/names.x86_64.elf"
rm -r "$work"
