# xref - the random C functions of roundtrip_globals.py
# Copyright (c) 2026 Alexander Panasenko
# Contact: alex@prod.codes
# Author: https://prod.codes/about/
# Project: https://github.com/alex09x/xref
# SPDX-License-Identifier: MIT OR Apache-2.0
"""Functions of 32-bit numbers that read tables, change globals and memory, choose with `switch` and call each other."""

import random

# The variables that are no u32.
KINDS = {"half0": "u16", "byte0": "u8", "tab0": "u8", "tab1": "i16"}
GLOBALS = ("glob0", "glob1", "glob2", "priv0", "priv1", "priv2")
NUMBERS = (1, 2, 3, 7, 10, 31, 255, 4096, 65535)
TYPES = """typedef unsigned char u8; typedef unsigned short u16; typedef unsigned u32;
typedef signed char i8; typedef short i16; typedef int i32;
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

        kind = self.random.randrange(12 if depth < 2 else 4)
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
        return f"({deeper()} {self.pick('+', '-', '*', '^', '&', '|')} {deeper()})"

    def choice(self, names, new):
        """A `switch` that sets `new`; some arms run on into the next one."""
        lines = [f"  u32 {new} = 0;", f"  switch ({self.value(names, 1)} {self.pick('& 7', '% 11')}) {{"]
        for arm in self.random.sample(range(9), self.random.randrange(4, 9)):
            ends = " break;" if self.random.random() < 0.8 else ""
            lines.append(f"    case {arm}: {new} = {self.value(names)};{ends}")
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
        lines = [f"u32 t{number}(u32 a, u32 b, u32 *p) {{"]
        for _ in range(self.random.randrange(2, 7)):
            line, new = self.statement(names)
            lines.append(line)
            names += [new] if new else []
        return "\n".join([*lines, f"  return {self.value(names)};", "}\n"])


def source(count, seed):
    made = Source(seed)
    return TYPES + made.variables() + FUNCTIONS + "".join(made.function(number) for number in range(count))
