// xref - the fixture args.x86_64.elf, args.framed.x86_64.elf and args.i386.elf: arguments on the stack
// Copyright (c) 2026 Alexander Panasenko
//
// Contact: alex@prod.codes
// Author: https://prod.codes/about/
// Project: https://github.com/alex09x/xref
// SPDX-License-Identifier: MIT OR Apache-2.0
//
// #494 to #497. window() is in args.x86_64.dll too, for the calling convention of Windows.

volatile int seen;
void note(int n) { seen = n; }
int area(int x, int y, int w, int h, int border, int extra) {
    note(border);
    return x * y + (w + border) * (h + border) + extra;
}
int window(int w, int h) { return area(3, 4, w, h, 2, 7) + 1; }

int add(int a, int b) { return a + b; }

#ifdef __x86_64__
struct parcel { long id, weight, count; };
long load(struct parcel p) { return p.weight * p.count + p.id; }
long send(long id, long weight, long count) {
    struct parcel p = { id, weight, count };
    return load(p) + 1;
}

struct record { long id; double weight; short kind; char zone, fragile; int count; };
volatile long last;
long show(long n) { last = n; return n; }
long price(struct record r) {
    long n = show(r.id);
    if (r.kind == 3) n += r.count;
    return r.fragile ? n : 0;
}
void keep(const struct record *r) { last = r->id; }
void print(struct record r) { keep(&r); }

long total(long a, long b, long c, long d, long e, long f, long g, long h) {
    return a + b * c + d * e + f * g + h;
}
long pass(long a, long b, long c, long d, long e, long f, long g, long h) {
    return total(a, b, c, d, e, f, h, g) + 1;
}
#endif
