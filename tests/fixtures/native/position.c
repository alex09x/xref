/*
 * XRef — code that asks for its own address, read by tests/native_position.rs
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

/* 32-bit code with -fpic gets its address with `call next; next: pop eax` and names tables, strings, variables and
 * the arms of a switch by their distance from the global offset table. */

int printf(const char *, ...);
int puts(const char *);
extern int shared;
static const int table[4] = { 3, 1, 4, 1 };
static int hidden = 7;
int own = 5;

double scale(double x, int n) { return x * 1.5 + n; }
int look(int unused, int i) { return table[i & 3]; }
int count(int by) { hidden += by; return hidden; }
#ifndef ALONE
int say(int n) { printf("value: %d", n); return puts("done"); }
int use(int n) { shared += n; own += n; return own; }
int (*pick(int n))(const char *) { return n ? puts : 0; }
#endif
int choose(int n)
{
    switch (n) {
    case 0: return own;
    case 1: return 11;
    case 2: return hidden;
    case 3: return 77;
    case 4: return n * 9;
    case 5: return -4;
    default: return 1;
    }
}
__attribute__((noinline)) int far(int a, int b) { return a * hidden - b; }
/* The address stays on the stack over the calls. */
int busy(int a, int b, int c, int d)
{
    int e = far(a, b), f = far(c, d), g = far(b, c), h = far(d, a);
    return table[e & 3] + table[f & 3] * g + table[h & 3] * own + a * b * c * d + hidden;
}
