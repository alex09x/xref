/* xref - 32-bit calls that pass numbers of several sizes in the same places (tests/native_passed.rs)
   Copyright (c) 2026 Alexander Panasenko
   Contact: alex@prod.codes
   Author: https://prod.codes/about/
   Project: https://github.com/alex09x/xref
   SPDX-License-Identifier: MIT OR Apache-2.0 */
#define ALONE __attribute__((noinline))
typedef long double L;
int calls;
ALONE double first(int n, double x) { calls++; return x - n; }
ALONE double last(double x, int n) { calls++; return x * n; }
ALONE L pick(int n, L x, L y) { calls++; return n ? x : y; }
ALONE L third(L x) { calls++; return x / 3; }
ALONE int whole(L x, int n, L y) { calls++; return n + (int)(x - y); }

/* [esp+8] is the upper half of a double for the first call and an int for the second one. */
double both(double x, int n) { return first(n ^ 5, x) + last(x, n + 8); }
/* An int where a long double was. */
int mix(L x, int n) { return whole(x, n, x) + (int)pick(n >> 3, x, x); }
/* b is kept right behind the arguments of pick. */
void keep(L *p, double a, int n, L b) { L r = third(pick(n >> 1, b / a, b)); *p = r + b; }
ALONE double choose(double a, double b, int k) { return *(k == 3 ? &b : &a) * 2; }
double chosen(double a, double b, int k) { return choose(b, a, k + 1); }
