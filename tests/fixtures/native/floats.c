/* xref - functions with results in floating point (#549)
   Copyright (c) 2026 Alexander Panasenko
   Contact: alex@prod.codes
   Author: https://prod.codes/about/
   Project: https://github.com/alex09x/xref
   SPDX-License-Identifier: MIT OR Apache-2.0 */
__attribute__((noinline)) double tens(int n) { return n < 0 ? 0.1 : 10.0; }
__attribute__((noinline)) double scale(double x, short power) { return x * tens(power); }
__attribute__((noinline)) double half(int n) { return n / 2.0; }
__attribute__((noinline)) float single(float a, float b) { return a * b + 1; }
__attribute__((noinline)) double most(double a, double b) { return a > b ? a : b; }
__attribute__((noinline)) void put(double *to, double v) { to[0] = v * 2; }
__attribute__((noinline)) int whole(double v) { return (int)(v + 0.5); }
__attribute__((noinline)) double twice(double v) { double s = scale(v, 3); return s + half(4) * s; }
__attribute__((noinline)) double pass(double v) { return twice(v); }
__attribute__((noinline)) int above(double v) { return twice(v) > 7; }
__attribute__((noinline)) double early(double v, int n) { if (n == 0) return v; return half(n) + v; }
double use(double *p) { put(p, 1); return tens(1) + single(1, 2) + most(3, 4) + whole(2) + twice(1) + pass(2) + above(3) + early(4, 5); }
