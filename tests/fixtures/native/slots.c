/* xref - sign extensions of stack slots, built without optimization (#532)
   Copyright (c) 2026 Alexander Panasenko
   Contact: alex@prod.codes
   Author: https://prod.codes/about/
   Project: https://github.com/alex09x/xref
   SPDX-License-Identifier: MIT OR Apache-2.0 */
__attribute__((noinline)) double tens(int n) { return n < 0 ? 0.1 : 10.0; }
double scale(double x, short power) { return x * tens(power); }
long place(long base, int step) { return base + step; }
long wide(int n, int by) { return (long)n * by; }
