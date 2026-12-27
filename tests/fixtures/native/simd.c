/* xref - numbers in floating point, and what else SIMD registers have (tests/native_simd.rs)
   Copyright (c) 2026 Alexander Panasenko
   Contact: alex@prod.codes
   Author: https://prod.codes/about/
   Project: https://github.com/alex09x/xref
   SPDX-License-Identifier: MIT OR Apache-2.0 */
typedef unsigned char u8; typedef unsigned u32; typedef unsigned long u64;

/* A constant from its bits, and 0.0 from `movi` (#562). */
double percent(double x) { return x / 100.0; }
double sum(const double *p, long n) { double s = 0.0; for (long i = 0; i < n; i++) s += p[i]; return s; }
/* Two comparisons in one, and a test for a NaN (#563). */
double inside(double x, double y) { return x > 0.0 && x < 1e6 ? x * y : 3.0; }
double number(double x, double y) { return x == x ? x : y; }
/* The width of a result and of a variable (#564). */
u64 store_one(u32 *p, u64 x) { u64 y = x; p[x & 3] = y; return y; }
u32 field_or_low(const u8 *p, u64 x, u32 y) { u8 v = x; if ((short)x <= 7) v = p[0]; return y < v; }
/* Doubles in a table and in a stack slot (#565). */
double choose(double x) { return x + (x <= 0.5 ? 3.0 : 0.5); }
double keep_over(double (*f)(double), double x, double y) { return f(x) + y; }
/* A register that has an address and numbers (#566). */
struct rec { u64 key; u32 flags; u32 h[4]; };
u64 reuse(struct rec *r, u64 x) {
    u64 key = r->key;
    for (u32 n = 0; n < 4; n++) r->h[n] ^= x + n;
    u32 low = (u32)(key - x) ^ r->flags;
    r->flags = x;
    return key + (u8)low;
}
/* Choices with masks, and masks for the sign (#567). */
double less(double x, double y) { return x < y ? 1.5 : y; }
float lessf(float x, float y) { return x <= y ? 1.5f : y; }
int ordered(double a, double b, double c) { return a < b && b < c; }
double cut(double x) { return (double)(int)x; }
double with_sign(double x, double y) { return __builtin_copysign(x, y); }
double below(double x) { return -__builtin_fabs(x); }
double sizes(const double *a, long n) { double s = 0; for (long i = 0; i < n; i++) s += __builtin_fabs(a[i]); return s; }
/* Two fields of a structure in one move (#568). */
struct pair { u64 a, b; };
struct four { struct pair p, q; };
u64 use(struct four *r) { return r->p.a ^ r->p.b * 3 ^ r->q.b; }
u64 pass(struct four *r, u64 i) { struct four t = *r; t.p.b += i; return use(&t); }
/* Parameters that wait on the stack (#569). */
double half(double x) { return x * 0.5; }
double keep(double x, double y) { return half(y) * x; }
/* A counter is no result (#570). */
float scale(float x, double y, long n) {
    float s = x;
    double d = y;
    for (long i = 0; i < n; i++) { s = s * 1.1f + 0.1f; d = d * 1.5; }
    return s + (float)d;
}
/* A division that rounds once (#571). */
double ratio(double x, double y) { float a = (float)x; float b = (float)y; double h = half(x); return h + a / b; }
