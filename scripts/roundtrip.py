#!/usr/bin/env python3
# xref - compile random C functions, list them, compile the listings again and compare the results
# Copyright (c) 2026 Alexander Panasenko
# Contact: alex@prod.codes
# Author: https://prod.codes/about/
# Project: https://github.com/alex09x/xref
# SPDX-License-Identifier: MIT OR Apache-2.0
"""roundtrip.py XREF COUNT SEED [ARCH...]   list COUNT random functions and compare what they compute
roundtrip.py --source COUNT SEED          print the source alone (tests/fixtures/native/mixed.c)

Needs clang and ld.lld. A function that differs prints with its first pair of arguments, the result of the
source and that of the listing, and then as C and as its listing. The exit status says whether one does; what
does not compile, such as a listing with an instruction that is left as a comment, is only counted."""

import collections
import random
import re
import subprocess
import sys
import tempfile
from pathlib import Path

HEADER = Path(__file__).resolve().parent.parent / "tests" / "fixtures" / "native"
FLAGS = "-ffreestanding -fwrapv -w -fno-vectorize -fno-slp-vectorize -fno-unroll-loops".split()
TYPES = ["u8", "u16", "u32", "u64", "i8", "i16", "i32", "i64"]
TYPEDEFS = """typedef unsigned char u8; typedef unsigned short u16; typedef unsigned u32; typedef unsigned long u64;
typedef signed char i8; typedef short i16; typedef int i32; typedef long i64;
"""
# What the functions call; `roundtrip.h` has the same for the listings.
CALLED = """__attribute__((noinline)) u64 mix(u64 a, u64 b) { return a * 3 + (b ^ a >> 7); }
__attribute__((noinline)) u32 low(u32 a, i32 b) { return a / 3 - b; }
__attribute__((noinline)) u64 sign(i64 a) { return a < 0 ? -a : a >> 1; }
"""
CONSTANTS = [1, 2, 3, 5, 7, 9, 10, 48, 58, 100, 127, 128, 200, 255, 256, 1000, 32767, 65535]
CONSTANTS += [2**31 - 1, 2**31, 2**32 - 1]


class Source:
    """Functions of two arguments that mix the widths and the signs of integers."""

    def __init__(self, seed):
        self.random = random.Random(seed)

    def constant(self, ty):
        bits = int(ty[1:])
        value = self.random.choice(CONSTANTS) & ((1 << (bits - (ty[0] == "i"))) - 1)
        suffix = "ul" if bits == 64 else "u" if ty[0] == "u" else ""
        return f"({ty}){value}{suffix}" if value else f"({ty})1"

    def operand(self, names, ty):
        return f"({ty}){self.random.choice(names)}" if self.random.random() < 0.75 else self.constant(ty)

    def expression(self, names, ty):
        pick, kind = self.random.choice, self.random.random()
        left = self.operand(names, ty)
        if kind < 0.04 and ty in ("u32", "u64"):
            return self.bits(self.operand(names, ty), ty)
        if kind < 0.45:
            return f"{left} {pick(['+', '-', '*', '&', '|', '^'])} {self.operand(names, ty)}"
        if kind < 0.62:
            return f"{left} {pick(['<<', '>>'])} {self.random.randrange(1, min(int(ty[1:]), 31))}"
        if kind < 0.72:
            return f"{left} {pick(['/', '%'])} {pick([3, 5, 7, 10, 16])}"
        if kind < 0.88:
            return f"{left} {pick(['<', '<=', '>', '>=', '==', '!='])} {self.operand(names, ty)}"
        other = pick(TYPES)
        test = f"{self.operand(names, other)} {pick(['<', '>=', '==', '>'])} {self.operand(names, other)}"
        return f"({test}) ? {left} : {self.operand(names, ty)}"

    def bits(self, value, ty):
        """Rotations and what counts or turns around the bits of a value."""
        width, pick = int(ty[1:]), self.random.choice
        places, long = self.random.randrange(1, width), "l" if ty == "u64" else ""
        turned = f"({value}) << {places} | ({value}) >> {width - places}"
        return pick([turned, turned, f"__builtin_clz{long}(({value}) | 1)", f"__builtin_bswap{width}({value})"])

    def function(self, number):
        pick = self.random.choice
        names, lines = ["a", "b"], []
        for index in range(self.random.randrange(2, 7)):
            ty, kind = pick(TYPES), self.random.random()
            if self.random.random() < 0.12:
                called = pick(["mix({}, {})", "low({}, {})", "sign({})"])
                lines.append(f"{ty} v{index} = ({ty}){called.format(pick(names), pick(names))};")
                names.append(f"v{index}")
            elif kind < 0.6 or len(names) < 4:
                lines.append(f"{ty} v{index} = ({ty})({self.expression(names, ty)});")
                names.append(f"v{index}")
            elif kind < 0.8:
                name = pick(names[2:])
                lines.append(f"if ({self.expression(names, ty)}) {name} += {pick(names)}; else {name} ^= {pick(names)};")
            else:
                name, counter = pick(names[2:]), pick(["u32", "u64", "u8"])
                step = f"{name} = {name} * 3 + ({pick(TYPES)}){pick(names)} + n;"
                lines.append(f"{{ {counter} n = ({counter})(({pick(names)} & 7) + 1); do {{ {step} }} while (--n); }}")
        ty = pick(TYPES)
        short = self.random.random() < 0.6
        value = f"({ty})({self.expression(names[-3:], ty)})" if short else f"(u64)({' + '.join(names[2:])})"
        body = "".join(f"  {line}\n" for line in lines)
        return f"u64 f{number}(u64 a, u64 b) {{\n{body}  return {value};\n}}\n"


def source(count, seed):
    made = Source(seed)
    return TYPEDEFS + CALLED + "".join(made.function(number) for number in range(count))


def run(command, folder, check=True):
    return subprocess.run(command, cwd=folder, check=check, capture_output=True, text=True)


def wrapper(number, listing, arch):
    """The listing under another name, called with two arguments."""
    body = re.sub(rf"\bf{number}\(", f"x_{number}(", listing)
    ty = body.split(" ", 1)[0]
    # `int f()` and `u64 f()` with a value of 32 bits are the same code.
    low = f"(u{ty[1:]})" if ty in ("i8", "i16", "i32") else ""
    names = re.findall(r"\b(arg_\w+)\b", body[: body.index("{")])
    given = ", ".join({"arg_0": "a", "arg_1": "b"}.get(name, "0") for name in names)
    call = f"return (u64){low}x_{number}({given});"
    if ty == "void" and arch == "aarch64":
        # `ret` alone returns the first argument, which has the register of the result.
        call = f"x_{number}({given}); return a;"
    return f"static {body}\nstatic u64 w_{number}(u64 a, u64 b) {{ {call} }}\n"


def compare(xref, folder, count, arch, level):
    name = f"{arch}{level}"
    triple = f"--target={arch}-unknown-linux-gnu"
    run(["clang", triple, level, *FLAGS, "-fasynchronous-unwind-tables", "-c", "f.c", "-o", f"{name}.o"], folder)
    run(["ld.lld", "-static", "--eh-frame-hdr", "--build-id=none", "-e", "0", f"{name}.o", "-o", name], folder)
    symbols = run([xref, "-b", name, "sym", ""], folder).stdout
    places = {int(n): at for at, n in re.findall(r"^(0x[0-9a-f]+)\s+f(\d+)\b", symbols, re.M)}
    include, good, refused = f'#include "{HEADER / "roundtrip.h"}"\n', {}, collections.defaultdict(list)
    for number in range(count):
        text = run([xref, "-b", name, "c", places[number]], folder).stdout
        listing = wrapper(number, text[text.index("*/") + 2 :].strip(), arch)
        (folder / "one.c").write_text(include + listing)
        errors = run(["clang", "-fsyntax-only", "-w", "one.c"], folder, check=False).stderr
        if errors:
            refused[(re.findall(r"error: ([^\n]*)", errors) or ["?"])[0][:70]].append(f"f{number}")
        else:
            good[number] = listing
    calls = "".join(f"  compare({n}, f{n}, w_{n});\n" for n in good)
    declared = "".join(f"u64 f{n}(u64, u64);\n" for n in good)
    (folder / "all.c").write_text(f"{include}{declared}{''.join(good.values())}int main(void) {{\n{calls}}}\n")
    run(["clang", "-O0", "-w", "-fwrapv", "-fno-strict-aliasing", "all.c", "truth.o", "-o", "all"], folder)
    wrong = run(["./all"], folder).stdout.splitlines()
    print(f"{arch} {level}: {len(good)} of {count} listings compile, {len(wrong)} compute something else")
    for reason, names in refused.items():
        print(f"  {', '.join(names)}: {reason}")
    functions = (folder / "f.c").read_text().split("\nu64 ")
    for line in wrong:
        number = int(line.split(" ", 1)[0])
        print(f"  {line}\nu64 {functions[number + 1]}\n{good[number]}")
    return len(wrong)


def main():
    if sys.argv[1:2] == ["--source"]:
        sys.stdout.write(source(int(sys.argv[2]), int(sys.argv[3])))
        return 0
    if len(sys.argv) < 4:
        sys.exit(__doc__)
    xref, count, seed = str(Path(sys.argv[1]).resolve()), int(sys.argv[2]), int(sys.argv[3])
    with tempfile.TemporaryDirectory() as made:
        folder = Path(made)
        (folder / "f.c").write_text(source(count, seed))
        run(["clang", "-O1", *FLAGS, "-c", "f.c", "-o", "truth.o"], folder)
        archs = sys.argv[4:] or ["x86_64", "aarch64"]
        wrong = [compare(xref, folder, count, arch, level) for arch in archs for level in ("-O0", "-O1", "-O2")]
    return 1 if any(wrong) else 0


if __name__ == "__main__":
    sys.exit(main())
