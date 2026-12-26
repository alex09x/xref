// xref - what the pseudo-C of x86-64 code must not get wrong
// Copyright (c) 2026 Alexander Panasenko
//
// Contact: alex@prod.codes
// Author: https://prod.codes/about/
// Project: https://github.com/alex09x/xref
// SPDX-License-Identifier: MIT OR Apache-2.0

// Flags of bit tests and of a compare and swap (#453).
int is_space(unsigned char c) { return c == ' ' || c == '\t' || c == '\n' || c == '\r'; }

int in_set(const unsigned *set, unsigned c) { return (set[c >> 5] >> (c & 31)) & 1; }

int try_lock(int *lock, int owner) {
    int expected = 0;
    return __atomic_compare_exchange_n(lock, &expected, owner, 0, __ATOMIC_ACQUIRE, __ATOMIC_RELAXED);
}

// Counting bits (#473).
__attribute__((target("bmi,lzcnt")))
unsigned leading(unsigned x) { return x ? __builtin_clz(x) : 32; }
__attribute__((target("bmi,lzcnt")))
unsigned lowest(unsigned x) { return x ? __builtin_ctz(x) : 77; }

// A `switch` whose arms end with a short jump or a tail call (#470).
long a(void), b(void), c(void), d(void), e(void), f(void);

long pick(int k, long n) {
    long r = 0;
    switch (k) {
    case 0: r = a(); break;
    case 1: r = b(); break;
    case 2: r = c(); break;
    case 3: r = d(); break;
    case 4: r = e(); break;
    case 5: r = f(); break;
    }
    return r * n;
}

long forward(int k) {
    switch (k) {
    case 0: return a();
    case 1: return b();
    case 2: return c();
    case 3: return d();
    case 4: return e();
    case 5: return f();
    }
    return 0;
}

volatile long state;
long a(void) { return state + 1; }
long b(void) { return state + 2; }
long c(void) { return state + 3; }
long d(void) { return state + 4; }
long e(void) { return state + 5; }
long f(void) { return state + 6; }

// A call whose result only makes a value nothing reads (#471).
long total;
long store(long v) { total += v; return total; }
long work(long a) { return store(a) + 1; }
long used(long a) { return store(a) + 2; }
long caller(void) { work(3); return used(6); }

// Conditional tail calls (#472).
volatile long spaces, others;
void space(void) { spaces++; }
void other(void) { others++; }
void count(unsigned c) { if (c > 9) space(); else other(); }

long twice(long x) { spaces = x; return x * 2; }
long thrice(long x) { others = x; return x * 3; }
long choose(long x) { return x > 9 ? twice(x) : thrice(x); }

// A frame that opens after other instructions (#457).
struct order { long id, price, size, side; };
struct job { long header[8]; struct order o; };

void load(struct order *o, long id) { o->id = id; o->price = 5; o->size = 7; o->side = 1; }
long worth(const struct order *o) { return o->price * o->size; }
long check(long side) { return side + 1; }

long place(long id, long fee, long rate) {
    struct order o;
    load(&o, id);
    long cost = worth(&o) * rate;
    return check(o.side) + cost + fee;
}

long resend(const struct order *from, long fee) {
    struct job j;
    j.o = *from;
    return worth(&j.o) + fee;
}

// A variable in .bss passed by its address (#463).
long table[4];
long limits[4] = { 1, 2, 3, 4 };    

void read_into(long *to, long n) { for (long i = 0; i < n; i++) to[i] = i * 7; }

void load_table(void) { read_into(table, 4); }
void load_limits(void) { read_into(limits, 4); }
long first(void) { return table[0] + limits[0]; }

// A result that two conditions read: one call.
long probe(long v) { return v - total; }
long sign(long v) {
    long r = probe(v);
    if (r < 0) return store(v);
    if (r == 0) return choose(v);
    return v;
}
