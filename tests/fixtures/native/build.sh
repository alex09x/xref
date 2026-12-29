#!/bin/sh
# xref - rebuild the fixtures of this folder, and pascal/instances.*, with clang and lld (any host)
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

clang $target -O2 -fno-inline -fno-pic -c "$here/listings.c" -o "$work/listings.o"
clang $target -O1 -fno-inline -fno-pic -c "$here/loops.c" -o "$work/loops.o"
clang $target -c "$here/frames.s" -o "$work/frames.o"
ld.lld -static --eh-frame-hdr --build-id=none -e 0 "$work/listings.o" "$work/loops.o" "$work/frames.o" -o "$here/listings.x86_64.elf"

clang $target -c "$here/masks.s" -o "$work/masks.o"
ld.lld -static --eh-frame-hdr --build-id=none -e 0 "$work/masks.o" -o "$here/masks.x86_64.elf"
clang $target -c "$here/doubles.s" -o "$work/doubles.o"
ld.lld -static --eh-frame-hdr --build-id=none -e 0 "$work/doubles.o" -o "$here/doubles.x86_64.elf"
for name in strings table; do
  clang $target -O2 -ffreestanding -fno-pic -fasynchronous-unwind-tables -c "$here/$name.c" -o "$work/$name.o"
  ld.lld -static --eh-frame-hdr --build-id=none "$work/$name.o" -o "$here/$name.x86_64.elf"
done

clang $target -O2 -fPIC -c "$here/ops.c" -o "$work/ops.o"
ld.lld -shared --eh-frame-hdr --build-id=none "$work/ops.o" -o "$here/ops.x86_64.so"
clang -target aarch64-unknown-linux-gnu -fno-ident -O2 -fPIC -c "$here/ops.c" -o "$work/ops64.o"
ld.lld -shared --eh-frame-hdr --build-id=none "$work/ops64.o" -o "$here/ops.aarch64.so"

clang -target aarch64-unknown-linux-gnu -fno-ident -O1 -fno-inline -fno-pic -c "$here/signs.c" -o "$work/signs.o"
ld.lld -static --eh-frame-hdr --build-id=none -e 0 "$work/signs.o" -o "$here/signs.aarch64.elf"
clang -target aarch64-unknown-linux-gnu -c "$here/kept.s" -o "$work/kept.o"
ld.lld -static --eh-frame-hdr --build-id=none -e 0 "$work/kept.o" -o "$here/kept.aarch64.elf"

for arch in x86_64 aarch64; do
  clang -target $arch-unknown-linux-gnu -fno-ident -O2 -fno-inline -fno-pic -c "$here/widths.c" -o "$work/widths.o"
  ld.lld -static --eh-frame-hdr --build-id=none -e 0 "$work/widths.o" -o "$here/widths.$arch.elf"
done

for arch in x86_64 aarch64; do
  # `mixed.c`, `memory.c`, `numbers.c`, `flow.c` and `flowmem.c` without optimisation are `mixed0` and so on.
  for name in turned:1 casts:2 slots:0 calls:1 mixed:1 mixed:0 memory:1 memory:0 numbers:1 numbers:0 flow:1 flow:0 flow:2 \
    flowmem:1 flowmem:0 flowmem:2; do
    clang -target $arch-unknown-linux-gnu -fno-ident -O${name#*:} -ffreestanding -fwrapv -fno-pic -fno-vectorize \
      -fno-slp-vectorize -fno-unroll-loops -fno-math-errno -ffp-contract=off -fasynchronous-unwind-tables \
      -c "$here/${name%:*}.c" -o "$work/$arch.o"
    case $name in *mem*:0 | mixed:0 | numbers:0 | flow:0) name=${name%:0}0:0 ;; flow*:2) name=${name%:2}2:2 ;; esac
    ld.lld -static --eh-frame-hdr --build-id=none -e 0 "$work/$arch.o" -o "$here/${name%:*}.$arch.elf"
  done
done
for arch in x86_64 aarch64; do
  clang -target $arch-unknown-linux-gnu -fno-ident -O2 -ffreestanding -fno-inline -fno-pic -fno-vectorize \
    -fno-slp-vectorize -fno-unroll-loops -fno-math-errno -fasynchronous-unwind-tables -c "$here/simd.c" -o "$work/simd.o"
  ld.lld -static --eh-frame-hdr --build-id=none -e 0 "$work/simd.o" -o "$here/simd.$arch.elf"
done
clang -target aarch64-unknown-linux-gnu -fno-ident -O1 -ffreestanding -fno-pic -fasynchronous-unwind-tables -c "$here/floats.c" -o "$work/floats.o"
ld.lld -static --eh-frame-hdr --build-id=none -e 0 "$work/floats.o" -o "$here/floats.aarch64.elf"
clang -target aarch64-unknown-linux-gnu -c "$here/joined.s" -o "$work/joined.o"
ld.lld -static --eh-frame-hdr --build-id=none -e 0 "$work/joined.o" -o "$here/joined.aarch64.elf"

# The x87 unit: a `long double` on x86-64, and every number of 32-bit code without SSE.
for level in 1 0; do
  clang $target -O$level -w -ffreestanding -fwrapv -fno-pic -fno-vectorize -fno-slp-vectorize -fno-unroll-loops \
    -fno-math-errno -ffp-contract=off -fasynchronous-unwind-tables -c "$here/extended.c" -o "$work/extended.o"
  ld.lld -static --eh-frame-hdr --build-id=none -e 0 "$work/extended.o" -o "$here/extended$([ $level = 0 ] && echo 0).x86_64.elf"
done
clang -target i386-unknown-linux-gnu -fno-ident -O2 -w -mno-sse -ffreestanding -fno-pic -fno-math-errno -fno-unroll-loops \
  -fasynchronous-unwind-tables -c "$here/x87.c" -o "$work/x87.o"
ld.lld -static --eh-frame-hdr --build-id=none -e 0 "$work/x87.o" -o "$here/x87.i386.elf"
clang -target i386-unknown-linux-gnu -c "$here/status.s" -o "$work/status.o"
ld.lld -static --eh-frame-hdr --build-id=none -e 0 "$work/status.o" -o "$here/status.i386.elf"
# Position-independent code of 32 bits: clang asks for its address in each function, GCC calls a function for it.
short="-target i386-unknown-linux-gnu -fno-ident -O2 -mno-sse -ffreestanding -fasynchronous-unwind-tables"
clang $short -fno-pic -DALONE -c "$here/position.c" -o "$work/position.o"
ld.lld -static --eh-frame-hdr --build-id=none -e 0 "$work/position.o" -o "$here/position.i386.elf"
clang $short -fpic -DALONE -c "$here/position.c" -o "$work/position.o"
ld.lld -static --eh-frame-hdr --build-id=none -e 0 "$work/position.o" -o "$here/position.pic.i386.elf"
clang $short -fpic -c "$here/position.c" -o "$work/position.o"
ld.lld -shared --eh-frame-hdr --build-id=none "$work/position.o" -o "$here/position.i386.so"
for name in jumps locals pushes reuse; do
  clang -target i386-unknown-linux-gnu -c "$here/$name.s" -o "$work/$name.o"
  ld.lld -static --eh-frame-hdr --build-id=none -e 0 "$work/$name.o" -o "$here/$name.i386.elf"
done
clang $short -fno-pic -c "$here/passed.c" -o "$work/passed.o"
ld.lld -static --eh-frame-hdr --build-id=none -e 0 "$work/passed.o" -o "$here/passed.i386.elf"
clang $short -msse2 -fno-pic -c "$here/passed.c" -o "$work/passed.o"
ld.lld -static --eh-frame-hdr --build-id=none -e 0 "$work/passed.o" -o "$here/passed.sse2.i386.elf"
for name in swaps switches pushed; do
  clang $target -c "$here/$name.s" -o "$work/$name.o"
  ld.lld -static --eh-frame-hdr --build-id=none -e 0 "$work/$name.o" -o "$here/$name.x86_64.elf"
done
clang $target -O2 -ffreestanding -fno-pic -fasynchronous-unwind-tables -c "$here/lanes.c" -o "$work/lanes.o"
ld.lld -static --eh-frame-hdr --build-id=none -e 0 "$work/lanes.o" -o "$here/lanes.x86_64.elf"

clang $target -O2 -fno-inline -fno-pic -c "$here/args.c" -o "$work/args.o"
ld.lld -static --eh-frame-hdr --build-id=none -e 0 "$work/args.o" -o "$here/args.x86_64.elf"
clang $target -O2 -fno-inline -fno-pic -fno-omit-frame-pointer -c "$here/args.c" -o "$work/framed.o"
ld.lld -static --eh-frame-hdr --build-id=none -e 0 "$work/framed.o" -o "$here/args.framed.x86_64.elf"
clang -target i686-unknown-linux-gnu -fno-ident -O2 -fno-inline -fno-pic -c "$here/args.c" -o "$work/args32.o"
ld.lld -m elf_i386 -static --eh-frame-hdr --build-id=none -e 0 "$work/args32.o" -o "$here/args.i386.elf"
clang -target x86_64-pc-windows-msvc -fno-ident -O2 -fno-inline -c "$here/args.c" -o "$work/args.obj"
lld-link /dll /noentry /nodefaultlib /noimplib /Brepro /export:area /export:window "/out:$here/args.x86_64.dll" "$work/args.obj"

clang -target x86_64-apple-macos14 -fno-ident -O2 -c "$here/thunks.c" -o "$work/thunks.o"
ld64.lld -arch x86_64 -platform_version macos 14 14 -dylib -undefined dynamic_lookup -install_name thunks.dylib "$work/thunks.o" -o "$here/thunks.x86_64.dylib"

clang $target -O1 -fno-inline -fno-pic -c "$here/../pascal/instances.c" -o "$work/instances.o"
ld.lld -static --eh-frame-hdr --build-id=none -e 0 "$work/instances.o" -o "$here/../pascal/instances.x86_64.elf"
clang $target -O1 -g -fno-inline -fno-pic -fdebug-prefix-map="$here/../pascal"=/src -c "$here/../pascal/instances.cpp" -o "$work/debug.o"
ld.lld -static --eh-frame-hdr --build-id=none -e 0 "$work/debug.o" -o "$work/debug.elf"
llvm-objcopy --strip-all --keep-section='.debug_*' "$work/debug.elf" "$here/../pascal/instances.dwarf.x86_64.elf"
rm -r "$work"
