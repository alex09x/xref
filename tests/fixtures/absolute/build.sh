#!/bin/sh
# XRef - rebuild globals.x86_64.elf from globals.s with clang and lld (any host)
# Copyright (c) 2026 Alexander Panasenko
# Contact: alex@prod.codes
# Author: https://prod.codes/about/
# Project: https://github.com/alex09x/xref
# SPDX-License-Identifier: MIT OR Apache-2.0
set -eu
here=$(cd "$(dirname "$0")" && pwd)
work=$(mktemp -d)
clang -target x86_64-unknown-linux-gnu -c "$here/globals.s" -o "$work/globals.o"
ld.lld -static --eh-frame-hdr --build-id=none "$work/globals.o" -o "$here/globals.x86_64.elf"
rm -r "$work"
