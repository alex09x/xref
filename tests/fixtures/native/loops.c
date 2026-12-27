// xref - the fixture listings.x86_64.elf: what -O1 makes of loops and locals
// Copyright (c) 2026 Alexander Panasenko
//
// Contact: alex@prod.codes
// Author: https://prod.codes/about/
// Project: https://github.com/alex09x/xref
// SPDX-License-Identifier: MIT OR Apache-2.0
//
// #480, #486, #491 and #521.

/* n without its last `count` digits */
unsigned long cut(unsigned long n, long count) {
    for (; count > 0; count--) n /= 10;
    return n;
}

struct box { double weight; long id; };
struct shelf { const struct box *boxes; long count; };
double weigh(const struct shelf *s);
void put(double *to, const struct shelf *s) { *to = weigh(s); }
double weigh(const struct shelf *s) {
    double sum = 0;
    for (long i = 0; i < s->count; i++) sum += s->boxes[i].weight;
    return sum;
}

long text_at(const char *text, long length) { return text[length - 1]; }
long letters(long n) {
    char text[64];
    for (long i = 0; i < n; i++) text[i] = 'a' + i % 8;
    return text_at(text, n);
}

struct msg { long kind, a, b, c, d; };
long out, seen;
long after(long prev) { return prev > 100 ? 0 : prev * 3 + seen; }
void send_msg(const struct msg *m) { out += m->kind + m->a * 3 + m->b * 5 + m->c * 7 + m->d * 9; }
void reuse(long n) {
    struct msg m = { 0 };
    for (long i = 0; i < n; i++) { send_msg(&m); m.d += i; m.a = after(m.d); }
}
