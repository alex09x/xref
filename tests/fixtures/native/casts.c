/* xref - the widths and the signs of values (#539 to #544)
   Copyright (c) 2026 Alexander Panasenko
   Contact: alex@prod.codes
   Author: https://prod.codes/about/
   Project: https://github.com/alex09x/xref
   SPDX-License-Identifier: MIT OR Apache-2.0 */
typedef unsigned char u8; typedef unsigned short u16; typedef unsigned u32; typedef unsigned long u64;
typedef signed char i8; typedef long i64;
u64 word(u64 a)          { return (u16)(a * 5) + 127ul; }
u32 pick(u32 a, u32 b)   { return a != b ? (u8)b : 255; }
u64 twice(u64 b)         { return ((u32)b >> 13 & 7) + b; }
i64 top(u64 a)           { return (i8)(a * 127); }
i64 sum(int a, int b)    { return (i64)a + b; }
u32 third(u32 a)         { return a / 3; }
int fifth(int a)         { return a / 5; }
int full(u32 a, short b) { return b != -1 ? a : 3; }
int item(int *p, int i)  { return p[i]; }
