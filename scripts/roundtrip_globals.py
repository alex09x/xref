#!/usr/bin/env python3
# xref - the round trip for code with globals, tables, switches and calls, in 32 and 64 bits
# Copyright (c) 2026 Alexander Panasenko
# Contact: alex@prod.codes
# Author: https://prod.codes/about/
# Project: https://github.com/alex09x/xref
# SPDX-License-Identifier: MIT OR Apache-2.0
"""roundtrip_globals.py [--32] [--pic] [--goto] [--objects DIR] [--keep DIR] XREF COUNT SEED...
roundtrip_globals.py --source COUNT SEED     print the source alone

Compiles COUNT random functions with -O0, -O1, -O2 and -Os, lists them with XREF, compiles the listings and compares
the results, the memory behind the pointer and the globals. The programs are static ELF files for Linux: on another
host they are only built, and `--keep DIR` says where. Run them there; a program prints the numbers of the functions
that differ and ends with a line `9999`.

  --32            i386 code without SSE instead of x86-64 code
  --pic           position-independent code
  --goto          listings with the labels of the code, `xref c --goto`
  --objects DIR   DIR/SEED/f-O2.o and so on are another compiler's objects for the source of that seed

Needs clang, ld.lld, llvm-nm and llvm-objcopy."""

import argparse
import collections
import platform
import re
import struct
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from roundtrip_globals_sources import KINDS, source

LEVELS = ("-O0", "-O1", "-O2", "-Os")
FLAGS = ["-ffreestanding", "-fwrapv", "-w"]
COMPILE = ["-O0", "-fno-pic", "-fno-strict-aliasing", "-Wno-int-conversion", "-Wno-incompatible-pointer-types"]
TYPES = """typedef unsigned char u8; typedef unsigned short u16; typedef unsigned u32; typedef unsigned long long u64;
typedef signed char i8; typedef short i16; typedef int i32; typedef long long i64;
typedef u32 unk32; typedef u64 unk64; typedef u16 unk16; typedef u8 unk8; typedef SIZE usize;
typedef double f64; typedef float f32; typedef long double f80;
static u64 f64_bits(f64 x) { union { f64 f; u64 u; } v = { x }; return v.u; }
static f64 f64_from_bits(u64 x) { union { u64 u; f64 f; } v = { x }; return v.f; }
static u32 f32_bits(f32 x) { union { f32 f; u32 u; } v = { x }; return v.u; }
static f32 f32_from_bits(u32 x) { union { u32 u; f32 f; } v = { x }; return v.f; }
static f80 f80_from_bits(u64 mantissa, u16 high) { union { struct { u64 m; u16 h; } b; f80 f; } v = { { mantissa, high } }; return v.f; }
static u16 fnstcw(void) { u16 word; __asm__("fnstcw %0" : "=m"(word)); return word; }
static i64 llrintl(f80 x) { i64 r; __asm__ volatile("fistpll %0" : "=m"(r) : "t"(x) : "st"); return r; }
#define isnan(x) __builtin_isnan(x)
#define NAN __builtin_nanf("")
#define INFINITY __builtin_inff()
#ifdef __i386__
/* What the compiler calls to divide 64 bits. */
u64 __udivmoddi4(u64 x, u64 y, u64 *rest) {
    u64 found = 0, left = 0;
    for (int bit = 63; bit >= 0; bit--) {
        left = left << 1 | (x >> bit & 1);
        if (left >= y) left -= y, found |= 1ull << bit;
    }
    if (rest) *rest = left;
    return found;
}
u64 __udivdi3(u64 x, u64 y) { return __udivmoddi4(x, y, 0); }
u64 __umoddi3(u64 x, u64 y) { u64 left; __udivmoddi4(x, y, &left); return left; }
i64 __divdi3(i64 x, i64 y) {
    u64 found = __udivdi3(x < 0 ? -(u64)x : x, y < 0 ? -(u64)y : y);
    return (x < 0) != (y < 0) ? -found : found;
}
i64 __moddi3(i64 x, i64 y) { return x - __divdi3(x, y) * y; }
#endif
#define fabsl __builtin_fabsl
#define M_LN2l 0.693147180559945309417232121458176568L
"""
# The arguments that each function runs with, the comparison, and what a program without a C library needs.
HARNESS = """
static void put(int number, int i, int what) {
    char text[40]; int at = 40;
    text[--at] = '\\n';
    do text[--at] = '0' + what % 10; while (what /= 10);
    text[--at] = ' ';
    do text[--at] = '0' + i % 10; while (i /= 10);
    text[--at] = ' ';
    do text[--at] = '0' + number % 10; while (number /= 10);
    WRITE(text + at, 40 - at);
}
static const u32 N[] = { 0, 1, 2, 3, 4, 5, 6, 7, 8, 10, 31, 77, 255, 256, 65535, 65536, 0x7fffffff, 0x80000000,
    0xffffffff, 0xfffffff0, 123456789 };
static void check(int number, u32 (*wanted)(u32, u32, u32 *), u32 (*found)(u32, u32, u32 *)) {
    const int count = sizeof N / 4;
    for (int i = 0; i < count * count; i++) {
        u32 a = N[i / count], b = N[i % count], p[4], q[4];
        for (int k = 0; k < 4; k++) p[k] = q[k] = N[(i * 7 + k * 5) % count];
        int bad = wanted(a, b, p) != found(a, b, q);
        for (int k = 0; k < 4; k++) if (p[k] != q[k]) bad |= 2;
        bad |= 4 * differs();
        if (bad) { put(number, i, bad); same(); return; }
    }
}
"""
SYSTEM = {
    64: {
        "WRITE": '__asm__ volatile("syscall" : "=a"(r) : "a"(1), "D"(1), "S"(t), "d"(n) : "memory", "rcx", "r11")',
        "EXIT": '__asm__ volatile("syscall" : : "a"(60), "D"(0))',
        "START": '__asm__("andq $-16, %rsp; call run_all")',
    },
    32: {
        "WRITE": '__asm__ volatile("int $0x80" : "=a"(r) : "a"(4), "b"(1), "c"(t), "d"(n) : "memory")',
        "EXIT": '__asm__ volatile("int $0x80" : : "a"(1), "b"(0))',
        "START": '__asm__("andl $-16, %esp; call run_all")',
    },
}


def run(command, folder, check=True):
    done = subprocess.run(command, cwd=folder, check=False, capture_output=True, text=True)
    if check and done.returncode:
        sys.exit(f"{' '.join(map(str, command))}\n{done.stderr[:3000]}")
    return done


def loaded(data, bits):
    """The memory that the loader makes of an ELF file: its first address and the bytes."""
    start, sizes, entry = (32, 54, "<I4xQQQQQ") if bits == 64 else (28, 42, "<IIIIII")
    offset = struct.unpack_from("<Q" if bits == 64 else "<I", data, start)[0]
    size, count = struct.unpack_from("<HH", data, sizes)
    parts = []
    for at in range(offset, offset + size * count, size):
        kind, place, address, _, in_file, in_memory = struct.unpack_from(entry, data, at)
        if kind == 1:
            parts.append((address, data[place : place + in_file].ljust(in_memory, b"\0")))
    first = min(address for address, _ in parts)
    image = bytearray(max(address + len(part) for address, part in parts) - first)
    for address, part in parts:
        image[address - first : address - first + len(part)] = part
    return first, bytes(image)


class Program:
    """One object of the source, linked, with the listings of its functions."""

    def __init__(self, options, folder, name):
        self.options, self.folder, self.name = options, folder, name
        # At the usual address, 0x400000, `1 << 22` would look like the start of the image.
        place = ["--image-base=0x5d3000", "-e", "0", f"{name}.o", "-o", name]
        run(["ld.lld", "-static", "--eh-frame-hdr", "--build-id=none", *place], folder)
        lines = run(["llvm-nm", name], folder).stdout
        self.symbols = [(int(at, 16), kind, symbol) for at, kind, symbol in re.findall(r"^(\w+) (\w) (\S+)$", lines, re.M)]
        self.places = {symbol: at for at, _, symbol in self.symbols}
        self.variables = {symbol: at for at, kind, symbol in self.symbols if kind in "dDbBrR"}
        self.first, self.image = loaded((folder / name).read_bytes(), options.bits)

    def at(self, address):
        return f"((usize)image + {address - self.first})"

    def listing(self, symbol):
        """The listing of a function, which works with a copy of the memory of the program."""
        goto = ["--goto"] if self.options.goto else []
        command = [self.options.xref, "-b", self.name, "c", *goto, hex(self.places[symbol])]
        text = run(command, self.folder).stdout
        body = text[text.index("*/") + 2 :].strip()
        comments = re.findall(r"/\* ([a-z][a-z0-9.]+) [^*]*(?:,|\[)[^*]*\*/", body)
        words = {"callers", "table", "truncates", "rounds", "after", "calls", "rodata"}
        left = [word for word in comments if word not in words and not re.match(r"help|mix|[re]?[abcds][xpli]$|r\d", word)]
        body = re.sub(r"/\*.*?\*/", "", body, flags=re.S)
        body = re.sub(r"(case \w+) \(0x[0-9a-f]+\):", r"\1:", body)

        def moved(match):
            address = int(match[0], 16)
            # `tab0[n + 5]` with an `n` below 0 names a place behind the image.
            inside = self.first <= address < self.first + len(self.image) + 0x10000
            return self.at(address) if inside else match[0]

        body = re.sub(r"(?<!return )\b0x[0-9a-f]{6}\b", moved, body)
        for name, address in self.variables.items():
            body = re.sub(rf"&{name}\b", self.at(address), body)
            body = re.sub(rf"(?<![.\w]){name}\b", f"(*({KINDS.get(name, 'u32')} *){self.at(address)})", body)
        body = re.sub(r"\b(t\d+|(?:help|mix)\d(?:\.\w+)?)\(", lambda match: f"x_{match[1].replace('.', '_')}(", body)
        return f"#error left {left[0]}\n{body}" if left else body

    def compare(self, count):
        """Builds the program that compares the functions with their listings; says how many it has."""
        options, folder = self.options, self.folder
        head = TYPES.replace("SIZE", "u64" if options.bits == 64 else "u32")
        helpers = [self.listing(symbol) for symbol in self.places if symbol.startswith(("help", "mix"))]
        head += "extern u8 image[];\n" + "".join(f"static {body[: body.index('{')]};\n" for body in helpers)
        head += "".join(f"static {body}\n" for body in helpers)
        good, refused = {}, collections.defaultdict(list)
        for number in (number for number in range(count) if f"t{number}" in self.places):
            body = self.listing(f"t{number}")
            given = {"arg_0": "a", "arg_1": "b", "arg_2": "(usize)p"}
            names = re.findall(r"\b(arg_\w+)\b", body[: body.index("{")])
            call = f"x_t{number}({', '.join(given.get(name, '0') for name in names)})"
            call = f"{call}; return 0;" if body.startswith("void ") else f"return {call};"
            code = f"static {body}\nstatic u32 w_{number}(u32 a, u32 b, u32 *p) {{ {call} }}\n"
            (folder / "one.c").write_text(head + code)
            errors = run([*options.clang, *COMPILE, "-fsyntax-only", "one.c"], folder, False).stderr
            if errors:
                refused[(re.findall(r"error: ([^\n]*)", errors) or ["?"])[0][:90]].append(f"t{number}")
            else:
                good[number] = code
        self.link(head, good)
        notes = "; ".join(f"{' '.join(names[:8])}: {error}" for error, names in refused.items())
        return f"{self.name[1:]}: {len(good)} of {count} listings compile {notes}".rstrip()

    def link(self, head, good):
        options, folder, name = self.options, self.folder, self.name
        sizes = {"arr": 32, "half0": 2, "byte0": 1}
        state = [(symbol, at - self.first, sizes.get(symbol, 4)) for symbol, at in self.variables.items()]
        state = [part for part in state if part[0].startswith(("glob", "priv", "arr", "half", "byte"))]
        code = head.replace("extern u8 image[];", f"_Alignas(4096) u8 image[] = {{{','.join(map(str, self.image))}}};")
        code += "".join(f"extern u8 st_{symbol}[];\n" for symbol, _, _ in state)
        each = "".join(
            f"for (int i = 0; i < {size}; i++) if (st_{symbol}[i] != image[{at} + i]) return {index};\n"
            for index, (symbol, at, size) in enumerate(state, 1)
        )
        code += f"static int differs(void) {{\n{each}return 0; }}\n"
        each = "".join(f"for (int i = 0; i < {size}; i++) image[{at} + i] = st_{symbol}[i];\n" for symbol, at, size in state)
        system = SYSTEM[options.bits]
        code += f"static void same(void) {{\n{each}}}\n"
        code += HARNESS.replace("WRITE(text + at, 40 - at);", f"long r, n = 40 - at; char *t = text + at; {system['WRITE']};")
        code += "".join(f"u32 t{number}(u32, u32, u32 *);\n" for number in good) + "".join(good.values())
        calls = "".join(f"    check({number}, t{number}, w_{number});\n" for number in good)
        # The addresses in tables, also in the global offset table, are those of the copy. One random number in
        # 100,000 looks like one.
        last = self.first + len(self.image)
        moved = f"if (*p >= {self.first} && *p < {last}) *p += (usize)image - {self.first};"
        code += f"static void move(void) {{ for (usize *p = (usize *)image; p < (usize *)(image + {len(self.image) & -(options.bits // 8)}); p++) {moved} }}\n"
        code += f"void run_all(void) {{\n    move();\n{calls}    put(9999, 0, 0);\n    {system['EXIT']};\n}}\n"
        code += f"__attribute__((naked)) void _start(void) {{ {system['START']}; }}\n"
        code += "".join(f"/* {4 * index}: {symbol} */\n" for index, (symbol, *_) in enumerate(state, 1))
        (folder / "all.c").write_text(code)
        run([*options.clang, *COMPILE, "-c", "all.c", "-o", "all.o"], folder)
        renamed = [part for symbol, _, _ in state for part in ("--globalize-symbol", symbol, "--redefine-sym", f"{symbol}=st_{symbol}")]
        run(["llvm-objcopy", *renamed, f"{name}.o", "source.o"], folder)
        command = ["ld.lld", "-static", "-e", "_start", "--build-id=none", "all.o", "source.o", "-o", f"run{name[1:]}"]
        run(command, folder)


def check(options, folder, seed):
    """The lines about the functions of one seed, and whether one of them differs."""
    folder = folder / str(seed)
    folder.mkdir(parents=True, exist_ok=True)
    (folder / "f.c").write_text(source(options.count, seed))
    lines, differ = [], False
    for level in LEVELS:
        name = f"f{level}"
        if options.objects:
            (folder / f"{name}.o").write_bytes((options.objects / str(seed) / f"{name}.o").read_bytes())
        else:
            build = [level, "-fpic" if options.pic else "-fno-pic", "-fasynchronous-unwind-tables"]
            run([*options.clang, *build, "-c", "f.c", "-o", f"{name}.o"], folder)
        lines.append(f"seed {seed} {Program(options, folder, name).compare(options.count)}")
        if options.runs:
            done = subprocess.run([str(folder / f"run{level}")], check=False, capture_output=True, text=True)
            wrong = [line for line in done.stdout.splitlines() if not line.startswith("9999")]
            if "9999" not in done.stdout:
                wrong.append(f"the program stopped with {done.returncode}")
            lines += [f"  t{line} differs" for line in wrong]
            differ |= bool(wrong)
    return lines, differ


def main():
    parser = argparse.ArgumentParser(usage=__doc__)
    parser.add_argument("--32", dest="bits", action="store_const", const=32, default=64)
    parser.add_argument("--pic", action="store_true")
    parser.add_argument("--goto", action="store_true")
    parser.add_argument("--source", action="store_true")
    parser.add_argument("--objects", type=Path)
    parser.add_argument("--keep", type=Path)
    parser.add_argument("arguments", nargs="+")
    options = parser.parse_args()
    if options.source:
        count, seed = map(int, options.arguments)
        print(source(count, seed), end="")
        return 0
    xref, count, *seeds = options.arguments
    options.xref, options.count = str(Path(xref).resolve()), int(count)
    options.runs = (sys.platform, platform.machine()) == ("linux", "x86_64")
    target = ["--target=i386-unknown-linux-gnu", "-mno-sse"] if options.bits == 32 else ["--target=x86_64-unknown-linux-gnu"]
    options.clang = ["clang", *target, *FLAGS, "-fno-vectorize", "-fno-slp-vectorize"]
    with tempfile.TemporaryDirectory() as folder, ThreadPoolExecutor(4) as pool:
        folder = options.keep.resolve() if options.keep else Path(folder)
        results = list(pool.map(lambda seed: check(options, folder, int(seed)), seeds))
    print("\n".join(line for lines, _ in results for line in lines))
    return int(any(differ for _, differ in results))


if __name__ == "__main__":
    sys.exit(main())
