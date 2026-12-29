# xref - the random C functions of roundtrip_globals.py
# Copyright (c) 2026 Alexander Panasenko
# Contact: alex@prod.codes
# Author: https://prod.codes/about/
# Project: https://github.com/alex09x/xref
# SPDX-License-Identifier: MIT OR Apache-2.0
"""Functions of 32-bit numbers that read tables, change globals and memory, choose with `switch` and call each other,
also with numbers in floating point. Those are exact: a few bits before the point and behind it."""

import random

# The variables that are no u32.
KINDS = {"half0": "u16", "byte0": "u8", "tab0": "u8", "tab1": "i16"}
GLOBALS = ("glob0", "glob1", "glob2", "priv0", "priv1", "priv2")
NUMBERS = (1, 2, 3, 7, 10, 31, 255, 4096, 65535)
TYPES = """typedef unsigned char u8; typedef unsigned short u16; typedef unsigned u32;
typedef signed char i8; typedef short i16; typedef int i32; typedef unsigned long long u64;
"""
FUNCTIONS = """__attribute__((noinline)) static u32 help0(u32 a, u32 b) { return (a ^ priv0) + tab2[b & 7]; }
__attribute__((noinline)) u32 help1(u32 a, u32 b) { glob0 += a; return b * 3 + arr[a & 7]; }
__attribute__((noinline)) static u32 help2(u32 a, u32 b) {
  switch (a & 7) {
    case 0: return b;
    case 1: return glob1 + 3;
    case 2: return b * a;
    case 3: priv1 ^= b; return 9;
    case 5: return b - 77;
    case 6: return b >> 3;
    default: return a + b;
  }
}
/* What takes numbers of several sizes. */
__attribute__((noinline)) double mix0(u32 n, double x) { return x + (i32)(n & 255); }
__attribute__((noinline)) static double mix1(double x, u32 n) { return x * 0.5 - (i32)(n & 63); }
__attribute__((noinline)) long double mix2(u32 n, long double x, long double y) { return n & 1 ? x : y; }
__attribute__((noinline)) static long double mix3(long double x, u32 n, float y) { return x - y * (i32)(n & 3); }
__attribute__((noinline)) double mix4(double x, double y, u32 n) { return *(n & 4 ? &y : &x) + 1; }
__attribute__((noinline)) static float mix5(float x, long double y, float z) { glob1++; return x < y ? z : y; }
__attribute__((noinline)) u32 mix6(u32 a, u64 b, u32 c) { return (a + (u32)(b >> 32) * 3) ^ (u32)b ^ c; }
/* Without another writer clang makes a flag of a variable that has two values. */
void keep(u32 x) { priv0 += x; priv1 ^= x; priv2 *= x; byte0 ^= x; for (u32 i = 0; i < 8; i++) arr[i] += x; }
"""


class Source:
    def __init__(self, seed):
        self.random = random.Random(seed)

    def pick(self, *choices):
        return self.random.choice(choices)

    def number(self):
        return f"{self.pick(*NUMBERS, self.random.randrange(1 << 31))}u"

    def variables(self):
        lines = []
        for index, (kind, limit) in enumerate((("u8", 1 << 8), ("i16", 30000), ("u32", 1 << 32), ("i32", 1 << 31))):
            values = ", ".join(f"{self.random.randrange(limit)}{'u' if kind == 'u32' else ''}" for _ in range(8))
            lines.append(f"{'static ' if index % 2 else ''}const {kind} tab{index}[8] = {{{values}}};")
        for index in range(3):
            for name in ("u32 glob", "static u32 priv"):
                value = f" = {self.random.randrange(1 << 20)}" if index else ""
                lines.append(f"{name}{index}{value};")
        lines.append("static u32 arr[8]; u16 half0 = 77; static u8 byte0;\n")
        return "\n".join(lines)

    def value(self, names, depth=0):
        """An expression over `names`; a deep one is a name or a number."""

        def deeper():
            return self.value(names, depth + 1)

        kind = self.random.randrange(16 if depth < 2 else 4)
        if kind < 2:
            return self.pick(*names)
        if kind == 2:
            return self.number()
        if kind == 3:
            return self.pick(*GLOBALS, "half0", "byte0")
        if kind == 4:
            return f"(u32)tab{self.random.randrange(4)}[{deeper()} & 7]"
        if kind == 5:
            return f"arr[{deeper()} & 7]"
        if kind == 6:
            compared = f"{deeper()} {self.pick('<', '>', '==', '!=', '<=', '>=')} {deeper()}"
            return f"({compared} ? {deeper()} : {deeper()})"
        if kind == 7:
            return f"({deeper()} {self.pick('<<', '>>')} {self.random.randrange(1, 31)})"
        if kind == 8:
            return f"help{self.random.randrange(3)}({deeper()}, {deeper()})"
        if kind == 9:
            return f"(u32)(i32){self.real(names, depth + 1)}"
        if kind == 10:
            return f"mix6({deeper()}, {self.long(names, depth + 1)}, {deeper()})"
        if kind == 11:
            # Compilers multiply by a magic number.
            divisor = self.pick(3, 5, 7, 10, 11, 60, 100, 1000, 3600)
            divided = self.pick(names[-1], deeper())
            if self.random.random() < 0.3:
                return f"(u32)((i32){divided} {self.pick('/', '%')} {divisor})"
            return f"({divided} {self.pick('/', '%')} {divisor})"
        return f"({deeper()} {self.pick('+', '-', '*', '^', '&', '|')} {deeper()})"

    def long(self, names, depth):
        """An expression of 64 bits."""
        return f"((u64){self.value(names, depth)} << 32 | {self.value(names, depth)})"

    def real(self, names, depth):
        """An expression in floating point."""

        def deeper():
            return self.real(names, depth + 1)

        def whole():
            return self.value(names, min(depth + 1, 2))

        kind = self.random.randrange(12 if depth < 4 else 3)
        if kind < 2:
            return f"({self.pick('double', 'long double', 'float')})(i32)({whole()} & 1023)"
        if kind == 2:
            return self.pick("0.5", "2.25", "-3.0", "100.0", "1.0L", "0.0")
        if kind == 3:
            return f"({deeper()} {self.pick('+', '-')} {deeper()})"
        if kind == 4:
            return f"({whole()} {self.pick('<', '==')} {whole()} ? {deeper()} : {deeper()})"
        if kind == 5:
            return f"({deeper()} {self.pick('<', '>=')} {deeper()} ? {deeper()} : {deeper()})"
        x, n = deeper(), whole()
        calls = [f"mix0({n}, {x})", f"mix1({x}, {n})", f"mix2({n}, {x}, {{}})", f"mix3({x}, {n}, {{}})"]
        calls += [f"mix4({x}, {{}}, {n})", f"mix5({x}, {{}}, {{}})"]
        call = self.pick(*calls)
        return call.format(*(deeper() for _ in range(call.count("{}"))))

    def choice(self, names, new):
        """A `switch` that sets `new`; some arms change another variable or run on into the next one."""
        lines = [f"  u32 {new} = 0;", f"  switch ({self.value(names, 1)} {self.pick('& 7', '% 11')}) {{"]
        for arm in self.random.sample(range(9), self.random.randrange(4, 9)):
            ends = " break;" if self.random.random() < 0.8 else ""
            change = ""
            if names[4:] and self.random.random() < 0.4:
                shift = f">>= {self.random.randrange(1, 20)}"
                change = f" {self.pick(*names[4:])} {self.pick(shift, '= ' + self.pick(*names), '+= b')};"
            lines.append(f"    case {arm}:{change} {new} = {self.value([*names, new])};{ends}")
        return "\n".join([*lines, f"    default: {new} += {self.value(names, 1)};", "  }"])

    def statement(self, names):
        """A statement, and the variable that it declares."""
        new = f"v{len(names) - 4}"
        kind = self.random.randrange(9)
        if kind < 3:
            return f"  u32 {new} = {self.value(names)};", new
        if kind == 3:
            return f"  {self.pick(*GLOBALS)} {self.pick('=', '+=', '^=')} {self.value(names)};", None
        if kind == 4:
            return f"  arr[{self.value(names, 1)} & 7] = {self.value(names)};", None
        if kind == 5:
            compared = f"{self.value(names)} {self.pick('<', '>', '==')} {self.value(names)}"
            store = f"p[{self.random.randrange(4)}] = {self.value(names)};"
            return f"  if ({compared}) {store} else byte0 += {self.value(names, 1)};", None
        if kind == 6:
            return self.choice(names, new), new
        if kind == 7:
            start = f"  u32 {new} = {self.value(names, 1)};\n"
            step = self.value([*names, new, "i"], 1)
            count = self.random.randrange(2, 9)
            return f"{start}  for (u32 i = 0; i < {count}; i++) {new} = {new} * 5 + {step};", new
        return f"  half0 = {self.value(names, 1)};", None

    def function(self, number):
        names = ["a", "b", "p[1]", "p[3]"]
        # The caller of a weak function knows nothing of its result.
        lines = [f"__attribute__((weak)) u32 t{number}(u32 a, u32 b, u32 *p) {{"]
        for _ in range(self.random.randrange(2, 7)):
            line, new = self.statement(names)
            lines.append(line)
            names += [new] if new else []
        return "\n".join([*lines, f"  return {self.value(names)};", "}\n"])


def source(count, seed):
    made = Source(seed)
    functions = "".join(made.function(number) for number in range(count))
    # A caller shows that the result stands in `eax`: GCC can leave a number of a dropped call in `xmm0`, too.
    called = "".join(f"  found ^= t{number}(a, b, p);\n" for number in range(count))
    caller = f"u32 every(u32 a, u32 b, u32 *p) {{\n  u32 found = 0;\n{called}  return found;\n}}\n"
    return TYPES + made.variables() + FUNCTIONS + functions + caller
