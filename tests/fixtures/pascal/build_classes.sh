#!/bin/sh
# xref - rebuild forms, generics, created and wide.x86_64.elf from their .s files with clang and lld
# Copyright (c) 2026 Alexander Panasenko
# Contact: alex@prod.codes
# Author: https://prod.codes/about/
# Project: https://github.com/alex09x/xref
# SPDX-License-Identifier: MIT OR Apache-2.0
set -eu
here=$(cd "$(dirname "$0")" && pwd)
work=$(mktemp -d)
for name in forms generics created wide; do
    clang -target x86_64-unknown-linux-gnu -c "$here/$name.s" -o "$work/$name.o"
    ld.lld -static --eh-frame-hdr --build-id=none -e 0 "$work/$name.o" -o "$here/$name.x86_64.elf"
done
rm -r "$work"
