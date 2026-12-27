/* xref - results of calls that are cut, read twice or handed on, and signs of differences (#550 to #556)
   Copyright (c) 2026 Alexander Panasenko
   Contact: alex@prod.codes
   Author: https://prod.codes/about/
   Project: https://github.com/alex09x/xref
   SPDX-License-Identifier: MIT OR Apache-2.0 */
typedef unsigned char u8; typedef unsigned short u16; typedef unsigned u32; typedef unsigned long u64;
typedef signed char i8; typedef short i16; typedef int i32; typedef long i64;
#define CALLED __attribute__((noinline))

CALLED u64 mix(u64 a, u64 b) { return a * 3 + (b ^ a >> 7); }
CALLED u32 low(u32 a, u32 b) { return a / 3 - b; }
CALLED u64 size(i64 a) { return a < 0 ? -a : a >> 1; }

/* Half of a result, and a word of one. */
u64 half(u64 a) { u32 cut = size(a); return a + cut; }
u64 word(u32 a, u32 b) { u16 cut = low(a, b); return (u64)a + cut; }
u64 fits(u32 a, u32 b) { return low(a, b) % 1000; }

/* A result that is read more than once, and a parameter that is read behind the call. */
u64 again(i64 a) { u64 got = size(a); return mix(got, got) + got; }
u64 behind(u64 a, u64 b) { return mix(b, 5) * b + a; }
u64 chosen(u64 a, i32 b) { u64 got = (u8)mix(a, a); return b < (i32)got ? got : got + 1; }

/* A parameter whose low half is compared goes on as a whole. */
u64 hands_on(u64 a) { return (i32)a < 5 ? 0 : mix(a, 1); }

/* The sign of a difference is no comparison. */
u64 below(i32 a, i32 b) { return (i32)(a - b) < 0 ? a : b; }
u64 before(i8 a, i8 b) { return (i8)(a - b) >= 0; }

/* A quotient of an `int` that is compared without a sign. */
u64 far(i32 a) { return (u32)(a / 7) - 2 < 49 ? 128 : 5; }
u64 longer(i64 a, i32 b) { return a < 8 ? 0xffffffffu : (i64)(i16)b; }

/* Rotations, and the second byte of a register. */
u32 turned(u32 a, u32 b) { return (a << 7 | a >> 25) + b; }
u64 second(u64 a) { return (a >> 8 & 0xff) * 3; }
u32 spun(u32 a, u32 n) { return a << (n & 31) | a >> (-n & 31); }
u32 stirred(u32 a) { u32 got = low(a, 1); return got << 7 | got >> 25; }
u32 zeros(u32 a) { return __builtin_clz(a | 1); }
u64 swapped(u64 a) { return __builtin_bswap64(a) + 1; }
