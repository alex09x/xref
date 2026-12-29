# xref - the random C functions of roundtrip.py
# Copyright (c) 2026 Alexander Panasenko
# Contact: alex@prod.codes
# Author: https://prod.codes/about/
# Project: https://github.com/alex09x/xref
# SPDX-License-Identifier: MIT OR Apache-2.0
"""Four kinds of functions: `Integers` mix the widths and the signs of integers, `Memory` works with a
structure behind a pointer and with copies of it, `Numbers` compute in floating point, and `Extended` with the
80 bits that a `long double` has on x86-64."""

import random

TYPES = ["u8", "u16", "u32", "u64", "i8", "i16", "i32", "i64"]
TYPEDEFS = """typedef unsigned char u8; typedef unsigned short u16; typedef unsigned u32; typedef unsigned long u64;
typedef signed char i8; typedef short i16; typedef int i32; typedef long i64;
"""
CONSTANTS = [1, 2, 3, 5, 7, 9, 10, 48, 58, 100, 127, 128, 200, 255, 256, 1000, 32767, 65535]
CONSTANTS += [2**31 - 1, 2**31, 2**32 - 1]


class Integers:
    """Functions of two arguments that mix the widths and the signs of integers."""

    # What the functions call; `roundtrip.h` has the same for the listings.
    HEAD = """__attribute__((noinline)) u64 mix(u64 a, u64 b) { return a * 3 + (b ^ a >> 7); }
__attribute__((noinline)) u32 low(u32 a, i32 b) { return a / 3 - b; }
__attribute__((noinline)) u64 sign(i64 a) { return a < 0 ? -a : a >> 1; }
"""
    SIGNATURE = ("u64", "u64 a, u64 b")
    ARGUMENTS = {"arg_0": "a", "arg_1": "b"}
    COMPARE = "compare"
    ARCHS = ("x86_64", "aarch64")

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
        return self.written(number, lines, value)

    def written(self, number, lines, value):
        returned, parameters = self.SIGNATURE
        body = "".join(f"  {line}\n" for line in lines)
        return f"{returned} t{number}({parameters}) {{\n{body}  return {value};\n}}\n"


class Memory(Integers):
    """Functions of a structure and a number: fields of all widths, an array, and copies of two fields."""

    HEAD = """struct pair { u64 f; i64 g; };
struct record { u8 a; i8 b; i16 c; u32 d; i32 e; struct pair p; u32 h[4]; };
__attribute__((noinline)) u64 total(const struct record *r) { return r->a + r->d * 3ul + r->p.f + r->p.g + r->h[3]; }
"""
    SIGNATURE = ("u64", "struct record *r, u64 x")
    ARGUMENTS = {"arg_0": "(void *)r", "arg_1": "x"}
    COMPARE = "compare_memory"
    FIELDS = ["r->a", "r->b", "r->c", "r->d", "r->e", "r->p.f", "r->p.g", "r->h[0]", "r->h[1]", "r->h[3]"]

    def place(self, names, fields):
        return self.random.choice(fields) if self.random.random() < 0.8 else f"r->h[{self.random.choice(names)} & 3]"

    def function(self, number):
        pick, chance = self.random.choice, self.random.random
        names, fields, lines = ["x"], list(self.FIELDS), []
        for index in range(self.random.randrange(3, 8)):
            ty, kind = pick(TYPES), chance()
            source = self.place(names, fields) if chance() < 0.5 else pick(names)
            if kind < 0.4 or len(names) < 3:
                lines.append(f"{ty} v{index} = ({ty})({source} {pick(['+', '-', '*', '&', '|', '^'])} ({ty}){pick(names)});")
                names.append(f"v{index}")
            elif kind < 0.6:
                lines.append(f"{self.place(names, fields)} = ({ty}){pick(names)};")
            elif kind < 0.7:
                lines.append(f"{self.place(names, fields)} {pick(['+=', '-=', '^=', '|='])} {pick(names)};")
            elif kind < 0.82:
                test = f"({ty}){source} {pick(['<', '>', '==', '!=', '>='])} ({ty}){pick([*names, '7', '100', '0'])}"
                changed = f"{pick(names[1:])} += {self.place(names, fields)};"
                lines.append(f"if ({test}) {self.place(names, fields)} = {pick(names)}; else {changed}")
            elif kind < 0.9:
                step = pick([f"{pick(names[1:])} += r->h[n];", f"r->h[n] ^= {pick(names)} + n;"])
                lines.append(f"for (u32 n = 0; n < 4; n++) {step}")
            elif "copy.f" not in fields:
                lines.append("struct pair copy = r->p;")
                fields += ["copy.f", "copy.g"]
            else:
                lines.append(pick(["r->p = copy;", f"{pick(names[1:])} += total(r);"]))
        return self.written(number, lines, f"(u64)({' + '.join(names[1:])})")


class Numbers(Integers):
    """Functions of two doubles, with values of type float and integers in between."""

    HEAD = """__attribute__((noinline)) double half(double x) { return x * 0.5; }
__attribute__((noinline)) float least(float x, float y) { return x < y ? x : y; }
"""
    SIGNATURE = ("double", "double x, double y")
    ARGUMENTS = {"arg_f0": "x", "arg_f1": "y", "arg_0": "x", "arg_1": "y"}
    COMPARE = "compare_numbers"
    CONSTANTS = ["0.5", "2.0", "3.0", "-1.25", "100.0", "1e-3", "0.0"]

    def one(self, names, ty="double"):
        value = self.random.choice(names) if self.random.random() < 0.8 else self.random.choice(self.CONSTANTS)
        return value if ty == "double" else f"(float){value}"

    def function(self, number):
        pick, chance = self.random.choice, self.random.random
        names, lines = ["x", "y"], []
        orders, compares = ["<", ">", "<=", ">="], ["<", ">", "<=", ">=", "==", "!="]
        for index in range(self.random.randrange(2, 7)):
            ty, kind = pick(["double", "double", "float"]), chance()
            single = "f" if ty == "float" else ""
            a, b, c, d = (self.one(names, ty) for _ in range(4))
            if kind < 0.42:
                value = f"{a} {pick(['+', '-', '*', '/'])} {b}"
            elif kind < 0.56:
                value = f"{a} {pick(compares)} {b} ? {c} : {d}"
            elif kind < 0.62:
                value = f"{a} {pick(orders)} {b} {pick(['&&', '||'])} {c} {pick(orders)} {d} ? {a} : {d}"
            elif kind < 0.72:
                value = pick([f"-({a})", f"__builtin_fabs{single}({a})", f"__builtin_sqrt{single}({a})"])
            elif kind < 0.8:
                integer = pick(["i32", "i64", "u32"])
                value = f"({integer})({a} >= 0 && {a} < 1e6 ? {a} : {pick(['3', '7'])}) {pick(['+', '*', '^'])} 5"
            elif kind < 0.86:
                value = pick([f"half({a})", f"least({a}, {b})"])
            else:
                lines.append(f"if ({a} {pick(orders)} {b}) {pick(names)} = {c} {pick(['+', '*'])} {d};")
                continue
            lines.append(f"{ty} v{index} = {value};")
            names.append(f"v{index}")
        return self.written(number, lines, " + ".join(names[-3:]))


class Extended(Numbers):
    """Functions of two long doubles and a structure with numbers of each type, which only x86-64 code has."""

    HEAD = """struct numbers { float f; double d; long double e; i16 s; i32 i; i64 l; };
__attribute__((noinline)) long double third(long double x) { return x / 3.0L; }
__attribute__((noinline)) long double most(const long double *x, long double y) { return *x > y ? *x : y; }
"""
    SIGNATURE = ("long double", "struct numbers *r, long double x, long double y")
    ARGUMENTS = {"arg_0": "(void *)r", "arg_6": "x", "arg_8": "y"}
    COMPARE = "compare_extended"
    ARCHS = ("x86_64",)
    CONSTANTS = ["0.5", "2.0", "0.1", "1.0", "-3.0", "0.1L", "3.14159265358979323846L", "1e-3L", "0.1f", "1e30L"]
    FIELDS = ["r->f", "r->d", "r->e", "r->s", "r->i", "r->l"]

    def one(self, names, ty="long double"):
        kind = self.random.random()
        return self.random.choice(names if kind < 0.6 else self.CONSTANTS if kind < 0.75 else self.FIELDS)

    def function(self, number):
        pick, chance = self.random.choice, self.random.random
        names, lines = ["x", "y"], []
        orders, compares = ["<", ">", "<=", ">="], ["<", ">", "<=", ">=", "==", "!="]
        small = lambda value: f"({value} > -1e4L && {value} < 1e4L ? {value} : 7.75L)"
        for index in range(self.random.randrange(2, 8)):
            kind, (a, b, c, d) = chance(), (f"(long double){self.one(names)}" for _ in range(4))
            if kind < 0.4:
                value = f"{a} {pick(['+', '-', '*', '/'])} {b}"
            elif kind < 0.5:
                value = f"{a} {pick(compares)} {b} ? {c} : {d}"
            elif kind < 0.58:
                value = pick([f"-({a})", f"__builtin_fabsl({a})", f"__builtin_sqrtl({a})"])
            elif kind < 0.64:
                value = pick([f"third({a})", f"most(&r->e, {a})"])
            elif kind < 0.72:
                name = pick(names)
                lines.append(f"{pick(self.FIELDS[:3])} = {name};")
                continue
            elif kind < 0.8:
                lines.append(f"{pick(self.FIELDS[3:])} = {small(pick(names))};")
                continue
            elif kind < 0.9 or len(names) < 3:
                lines.append(f"if ({a} {pick(orders)} {b}) {pick(names)} = {c} {pick(['+', '*'])} {d};")
                continue
            else:
                step = f"{pick(names)} = {pick(names)} * {pick(['0.5L', '1.5', '0.75f'])} + {pick(['n', b])};"
                lines.append(f"for (i32 n = r->i & 7; n > 0; n--) {step}")
                continue
            lines.append(f"long double v{index} = {value};")
            names.append(f"v{index}")
        lines.append(f"r->d = {names[-1]};")
        return self.written(number, lines, " + ".join(names[-3:]))


KINDS = {"integers": Integers, "memory": Memory, "numbers": Numbers, "extended": Extended}


def source(kind, count, seed):
    made = KINDS[kind](seed)
    return TYPEDEFS + made.HEAD + "".join(made.function(number) for number in range(count))
