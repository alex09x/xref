/* xref - 32-bit code that computes with the x87 unit alone (tests/native_x87.rs)
   Copyright (c) 2026 Alexander Panasenko
   Contact: alex@prod.codes
   Author: https://prod.codes/about/
   Project: https://github.com/alex09x/xref
   SPDX-License-Identifier: MIT OR Apache-2.0 */
struct numbers { float f; double d; long double e; short s; int i; long long l; };
double area(double r) { return 3.14159265358979323846 * r; }
float half(float x) { return x * 0.5f; }
__attribute__((noinline)) double third(double x) { return x / 3.0; }
__attribute__((noinline)) long double most(long double x, long double y) { return x > y ? x : y; }
double both(double x, float y, int z) { return third(x) + third(y) * z; }
void put(struct numbers *r, double x) { r->f = x; r->d = x * 2; r->e = x; r->s = x; r->i = x; r->l = x; }
long double calls(struct numbers *r, long double x) { return most(x, r->e) + most(r->d, 1.0L); }
double sum(const double *p, int n) { double s = 0; for (int i = 0; i < n; i++) s += p[i]; return s; }
int less(double x, double y) { return x < y; }
int trunc_(double x) { return (int)x; }
void nothing(double *p, double x) { *p = third(x); }
int uses(struct numbers *r, double x) { put(r, x); return r->i; }
double pass(double x) { return third(x * 2); }
double sq(double x) { return __builtin_sqrt(x) + __builtin_fabs(x); }
