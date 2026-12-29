#!/usr/bin/env python3
# xref - random functions with nested control flow for the round trip
# Copyright (c) 2026 Alexander Panasenko
# Contact: alex@prod.codes
# Author: https://prod.codes/about/
# Project: https://github.com/alex09x/xref
# SPDX-License-Identifier: MIT OR Apache-2.0
"""Functions of two integers with nested `switch`, fallthrough, early returns, `goto`, loops with `break` and
`continue`, divisions by constants and calls, for roundtrip.py; and the same with a structure behind a pointer."""

from roundtrip_sources import Integers, Memory

DIVISORS = (3, 5, 6, 7, 10, 11, 13, 60, 100, 125, 641, 1000, 3600, 86400, 16, -7)
STARTS = ("a", "b", "a >> 7", "b * 3", "a / 1000", "a ^ b")
RESULTS = ("x + y", "x ^ z", "y - z", "x", "(u64)x * y + z", "z / 10")
TYPES = ("u32", "i32", "u64", "i64", "i32", "u32", "u8", "i16")
OWN = ("x", "y", "z")


class Flow(Integers):
    """Functions of two integers that change three variables under nested control flow."""

    def variable(self):
        return self.random.choice(OWN * 2)

    def term(self):
        """A variable, a number or a part of an argument."""
        pick, kind = self.random.choice, self.random.random()
        if kind < 0.7:
            return self.variable()
        if kind < 0.92:
            return str(pick((1, 2, 3, 7, 11, 100, 255, 4096, 65535)))
        return pick(("(u32)a", "(i32)b", "(u8)a", "(i16)b"))

    def value(self):
        pick, kind = self.random.choice, self.random.random()
        left = self.term()
        if kind < 0.3:
            return f"{left} {pick(('+', '-', '*', '&', '|', '^'))} {self.term()}"
        if kind < 0.6:
            parts = (left, left, f"({left} + {self.term()})", f"({left} >> {self.random.randrange(1, 9)})")
            return f"{pick(parts)} {pick(('/', '/', '%'))} {pick(DIVISORS)}"
        if kind < 0.7:
            return f"{left} {pick(('<<', '>>'))} {self.random.randrange(1, 7)}"
        if kind < 0.84:
            return pick((f"mix({left}, {self.term()})", f"low({left}, {self.term()})", f"sign({left})"))
        return f"({self.test()}) ? {left} : {self.term()}"

    def test(self):
        if self.random.random() < 0.8:
            return f"{self.term()} {self.random.choice(('<', '>', '==', '!=', '<=', '>='))} {self.term()}"
        return f"low({self.term()}, {self.term()}) {self.random.choice(('<', '>', '=='))} {self.term()}"

    def statement(self, depth, indent):
        pick, kind, space = self.random.choice, self.random.random(), "    " * indent
        if depth <= 0 or kind < 0.42:
            return f"{space}{pick(OWN)} {pick(('=', '=', '=', '+=', '-=', '^='))} {self.value()};\n"
        if kind < 0.52:
            return f"{space}{pick(OWN)} /= {pick((3, 7, 10, 11, 100, 365))};\n"
        if kind < 0.66:
            text = f"{space}if ({self.test()}) {{\n{self.block(depth - 1, indent + 1)}{space}}}"
            other = self.random.random() < 0.5
            return text + (f" else {{\n{self.block(depth - 1, indent + 1)}{space}}}\n" if other else "\n")
        if kind < 0.84:
            return self.choice(depth, indent)
        if kind < 0.92:
            self.loops += 1
            count = f"i{self.loops}"
            head = f"{space}for (u32 {count} = 0; {count} < ({self.variable()} & {pick((3, 7))}); {count}++) {{\n"
            body = self.block(depth - 1, indent + 1)
            leaves = f"{space}    if ({self.test()}) {pick(('break', 'continue'))};\n"
            return f"{head}{body}{leaves}{self.block(0, indent + 1)}{space}}}\n"
        self.jumps = True
        return f"{space}if ({self.test()}) goto out;\n"

    def choice(self, depth, indent):
        """A `switch`; some arms run on into the next one, others return."""
        space, count = "    " * indent, self.random.choice((3, 4, 5, 6, 8))
        text = f"{space}switch ({self.variable()} & {self.random.choice((3, 7, 15))}) {{\n"
        for arm in self.random.sample(range(count + 2), count):
            text += f"{space}case {arm}:\n{self.block(depth - 1, indent + 1)}"
            end = self.random.random()
            if 0.3 <= end < 0.42:
                text += f"{space}    return {self.variable()} + {self.term()};\n"
            elif end >= 0.42:
                text += f"{space}    break;\n"
        if self.random.random() < 0.5:
            text += f"{space}default:\n{self.block(depth - 1, indent + 1)}"
        else:
            text += f"{space}default: break;\n"
        return f"{text}{space}}}\n"

    def block(self, depth, indent):
        return "".join(self.statement(depth, indent) for _ in range(self.random.randrange(1, 3)))

    def function(self, number):
        pick = self.random.choice
        self.loops, self.jumps = 0, False
        start = "".join(f"    {pick(TYPES)} {name} = {pick(STARTS)};\n" for name in OWN)
        body = "".join(self.statement(2, 1) for _ in range(self.random.randrange(2, 5)))
        end = f"out:\n    {pick(OWN)} = {self.value()};\n" if self.jumps else ""
        return f"u64 t{number}(u64 a, u64 b) {{\n{start}{body}{end}    return {pick(RESULTS)};\n}}\n"


FIELD_TYPES = ("u32", "i32", "u32", "i64", "u8", "i16")
FIELD_STARTS = ("a", "a >> 7", "r->d", "r->c", "r->p.f", "r->b", "r->e")


class FlowMemory(Flow):
    """The same control flow over the fields of a structure and one integer."""

    HEAD = Memory.HEAD + Flow.HEAD
    SIGNATURE, ARGUMENTS, COMPARE = Memory.SIGNATURE, Memory.ARGUMENTS, Memory.COMPARE

    def place(self):
        """A field, or an element of the array with an index that the code computes."""
        if self.random.random() < 0.8:
            return self.random.choice(Memory.FIELDS)
        return f"r->h[{self.random.choice(OWN)} & 3]"

    def term(self):
        if self.random.random() < 0.3:
            return f"({self.random.choice(FIELD_TYPES)}){self.place()}"
        # There is no `b`.
        return super().term().replace("(i32)b", "(i32)a").replace("(i16)b", "(i16)a")

    def statement(self, depth, indent):
        pick, space = self.random.choice, "    " * indent
        if self.random.random() >= 0.22:
            return super().statement(depth, indent)
        kind = self.random.random()
        if kind < 0.6:
            return f"{space}{self.place()} {pick(('=', '=', '+=', '^=', '-='))} {self.value()};\n"
        if kind < 0.8:
            return f"{space}{self.place()} /= {pick((3, 7, 10, 11, 100))};\n"
        return f"{space}{pick(OWN)} += {pick(('total(r)', 'r->p.f', 'r->h[2]'))};\n"

    def function(self, number):
        pick = self.random.choice
        self.loops, self.jumps = 0, False
        types = ("u32", "i32", "u64", "i64", "i32", "u8", "i16")
        start = "".join(f"    {pick(types)} {name} = {pick(FIELD_STARTS)};\n" for name in OWN)
        body = "".join(self.statement(2, 1) for _ in range(self.random.randrange(2, 5)))
        end = f"out:\n    {pick(OWN)} = {self.value()};\n" if self.jumps else ""
        return f"u64 t{number}(struct record *r, u64 a) {{\n{start}{body}{end}    return {pick(RESULTS)};\n}}\n"
