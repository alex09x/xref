#!/bin/sh
# XRef - rebuild the 32-bit x86 fixtures (app.elf, app.exe, lib.dll) with Homebrew LLVM, no SDKs
# Copyright (c) 2026 Alexander Panasenko
# Contact: alex@prod.codes
# Author: https://prod.codes/about/
# Project: https://github.com/alex09x/xref
# SPDX-License-Identifier: MIT OR Apache-2.0
#
# Built on macOS with Homebrew LLVM 20 and its lld (ld.lld, lld-link). The build runs in a temporary
# directory, so no home path reaches the binaries. The binaries are never run.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
llvm=/opt/homebrew/opt/llvm/bin
lld=/opt/homebrew/opt/lld/bin
work=$(mktemp -d /tmp/xref-i386.XXXXXX)
trap 'rm -rf "$work"' EXIT
cd "$work"
cp "$here/app.c" "$here/lib.c" "$here/lib.def" .
flags="-O1 -fno-omit-frame-pointer -fno-stack-protector -fasynchronous-unwind-tables"
# ELF32 i386: static, no C library, functions bounded by .eh_frame.
"$llvm/clang" --target=i686-linux-gnu $flags -fno-pic -nostdlib -static -fuse-ld=lld -B "$lld" -Wl,--build-id=none \
    -e mainCRTStartup app.c -o app.elf
# PE32 i386: a DLL and an executable importing from it. The executable calls `mix_in` through the
# `jmp [IAT]` thunk lld-link emits at the end of `.text`; merging `.textz` places code after it.
"$llvm/clang" --target=i686-pc-windows-msvc $flags -c lib.c -o lib.obj
"$lld/lld-link" /dll /nodefaultlib /noentry /def:lib.def /out:lib.dll /implib:lib.lib lib.obj
"$llvm/clang" --target=i686-pc-windows-msvc $flags -c app.c -o app.obj
"$lld/lld-link" /nodefaultlib /entry:mainCRTStartup /subsystem:console /dynamicbase /merge:.textz=.text /out:app.exe app.obj lib.lib
cp app.elf app.exe lib.dll "$here/"
