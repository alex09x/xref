// xref - the fixture listings.x86_64.elf, with loops.c and frames.s
// Copyright (c) 2026 Alexander Panasenko
//
// Contact: alex@prod.codes
// Author: https://prod.codes/about/
// Project: https://github.com/alex09x/xref
// SPDX-License-Identifier: MIT OR Apache-2.0
//
// Functions whose listings said something false or left something out (#479 to #499). build.sh builds it;
// the tests read it and never run it.

/* the number of decimal digits of n */
long digits(unsigned long n) {
    long count = 0;
    do count++; while (n /= 10);
    return count;
}

struct door { int open; };
void ring(void);

/* closes the door, and rings if it was open */
void shut(struct door *d) {
    int was = d->open;
    d->open = 0;
    if (was) ring();
}

long rings;
void ring(void) { rings++; }

#define KEEPS __attribute__((preserve_most))    /* the callee saves the registers it changes */

KEEPS void touch(long *p) { (*p)++; }

long first(long *a, long n) { touch(a); return n; }
long product(long *a, long *b) { touch(a); touch(b); return a[1] * b[1]; }
long pick(long *a, long *b, long other) {
    if (other) { a = b; touch(a); }
    return a[1];
}

long low(const signed char *p) { return *p; }
int below(const signed char *p, int n) { return *p < n; }
long back(const long *end, const int *by) { return end[*by]; }
long wrap(long a, long b) { return (signed char)(a + b); }

struct point { double x, y; };
double gap(double a, double b) { return __builtin_fabs(a - b); }
double minus(double a) { return -a; }
void mirror(struct point *p) { p->x = -p->x; }
double reach(double a, double b) { return gap(a, b) + minus(b); }

long hits, limit;
void hit(long v);
_Bool over(long v, _Bool enabled) {
    hit(v);
    return (v > limit) & enabled;
}
void hit(long v) { hits += v; }

/* the exponent of a * b */
long exponent(double a, double b) {
    double x = a * b;
    unsigned long bits;
    __builtin_memcpy(&bits, &x, 8);
    return (bits >> 52 & 0x7ff) - 1023;
}

/* x * 2^n */
double scale(double x, long n) {
    unsigned long bits = (unsigned long)(n + 1023) << 52;
    double power;
    __builtin_memcpy(&power, &bits, 8);
    return x * power;
}

struct page { long size; int users; };

/* one user less, returns how many are left */
int release(struct page *p) { return __atomic_sub_fetch(&p->users, 1, __ATOMIC_SEQ_CST); }

/* puts a new value in, returns the old one */
long replace(long *slot, long value) { return __atomic_exchange_n(slot, value, __ATOMIC_SEQ_CST); }

struct node { struct node *left, *right; long value; };
long total;
void add(const struct node *n) { total += n->value; }
void take(struct node *n) {
    if (n->value == 0) return;
    add(n);
    n->value = 0;
}
void walk(const struct node *n) {
    add(n);
    if (n->left) walk(n->left);
    add(n->right);
}

volatile long last;
void keep_last(long v) { last = v; }
KEEPS void note(long v) { keep_last(v); }
long after_note(void) { note(3); return last + 1; }

struct reading { double degrees, humidity, wind, rain; };
volatile long asked, alarms;
long following(long day) { asked++; return day + 1; }
void alarm_on(void) { alarms++; }
void check(const struct reading *week, long day) {
    if (week[following(day)].degrees > 30.0) alarm_on();
}

const char *find(const char *text, char c, long n) {
    while (n) {
        if (*text == c) return text;
        text++;
        n--;
    }
    return 0;
}
