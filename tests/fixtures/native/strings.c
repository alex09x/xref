/*
 * xref - fixture for the registers behind string instructions (#527)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

__attribute__((noinline)) long length(const char *s) { long n = -1; __asm__("repne scasb" : "+c"(n), "+D"(s) : "a"(0) : "memory", "cc"); return ~n - 1; }
__attribute__((noinline)) char *append(char *to, const char *from, long n) { __asm__ volatile("rep movsb" : "+c"(n), "+D"(to), "+S"(from) :: "memory"); *to = 0; return to; }
__attribute__((noinline)) int same(const char *a, const char *b, long n) { __asm__("repe cmpsb" : "+c"(n), "+S"(a), "+D"(b) :: "memory", "cc"); return n == 0; }
void _start(void) { static char b[32]; append(b, "abc", length("abc")); same(b, "abc", 3); for (;;); }
