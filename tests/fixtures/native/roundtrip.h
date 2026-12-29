/* xref - compares the functions of a source with their listings, compiled again (tests/roundtrip.rs,
   scripts/roundtrip.py)
   Copyright (c) 2026 Alexander Panasenko
   Contact: alex@prod.codes
   Author: https://prod.codes/about/
   Project: https://github.com/alex09x/xref
   SPDX-License-Identifier: MIT OR Apache-2.0 */
#include <math.h>
#include <setjmp.h>
#include <signal.h>
#include <stdio.h>
#include <string.h>
#include <unistd.h>
typedef unsigned char u8; typedef unsigned short u16; typedef unsigned u32; typedef unsigned long u64;
typedef signed char i8; typedef short i16; typedef int i32; typedef long i64;
typedef u64 unk64; typedef u64 usize; typedef u32 unk32;
typedef unsigned __int128 u128; typedef __int128 i128;
typedef double f64; typedef float f32;
#if __LDBL_MANT_DIG__ == 64
typedef long double f80;
#undef M_PIl
#undef M_LN2l
#undef M_LOG2El
#define M_PIl 3.141592653589793238462643383279502884L
#define M_LN2l 0.693147180559945309417232121458176568L
#define M_LOG2El 1.442695040888963407359924681001892137L
#endif

/* A number and its bits. */
static inline u64 f64_bits(f64 x) { union { f64 f; u64 u; } v = { x }; return v.u; }
static inline f64 f64_from_bits(u64 x) { union { u64 u; f64 f; } v = { x }; return v.f; }
static inline u32 f32_bits(f32 x) { union { f32 f; u32 u; } v = { x }; return v.u; }
static inline f32 f32_from_bits(u32 x) { union { u32 u; f32 f; } v = { x }; return v.f; }

#if __LDBL_MANT_DIG__ == 64
static inline f80 f80_from_bits(u64 mantissa, u16 high) {
    union { struct { u64 m; u16 h; } b; f80 f; } v = { { mantissa, high } };
    return v.f;
}
static inline u16 fnstcw(void) { u16 word; __asm__("fnstcw %0" : "=m"(word)); return word; }
#endif

/* Whether `-x` does not fit the type of `x`. */
#define neg_overflow(x) __builtin_sub_overflow(0, x, &(typeof(x)){0})
#define sub_overflow(x, y) __builtin_sub_overflow(x, y, &(typeof(y)){0})

/* The names of `arm_acle.h`. */
#define __clz(x) clz32(x)
#define __clzll(x) clz64(x)
#define __rbit(x) __builtin_bitreverse32(x)
#define __rbitll(x) __builtin_bitreverse64(x)
static inline u32 clz32(u32 x) { return x ? __builtin_clz(x) : 32; }
static inline u32 clz64(u64 x) { return x ? __builtin_clzl(x) : 64; }

/* What the functions of `scripts/roundtrip.py` work with and call. */
struct pair { u64 f; i64 g; };
struct record { u8 a; i8 b; i16 c; u32 d; i32 e; struct pair p; u32 h[4]; };
static u64 total(const struct record *r) { return r->a + r->d * 3ul + r->p.f + r->p.g + r->h[3]; }
static double half(double x) { return x * 0.5; }
static float least(float x, float y) { return x < y ? x : y; }
static u64 mix(u64 a, u64 b) { return a * 3 + (b ^ a >> 7); }
static u32 low(u32 a, i32 b) { return a / 3 - b; }
static u64 sign(i64 a) { return a < 0 ? -a : a >> 1; }

#if __LDBL_MANT_DIG__ == 64
struct numbers { float f; double d; long double e; i16 s; i32 i; i64 l; };
static long double third(long double x) { return x / 3.0L; }
static long double most(const long double *x, long double y) { return *x > y ? *x : y; }
#endif

static sigjmp_buf late;
static void rang(int number) { siglongjmp(late, number); }
/* Says that a listing does not end or crashes, and leaves the function that compares it. */
#define WATCH(number) \
    const int numbers[] = { SIGALRM, SIGSEGV, SIGBUS, SIGILL, SIGFPE, SIGTRAP }; \
    for (int i = 0; i < 6; i++) signal(numbers[i], rang); \
    const int came = sigsetjmp(late, 1); \
    if (came) { \
        printf("%d %s\n", number, came == SIGALRM ? "does not end" : "crashes"); \
        return; \
    } \
    alarm(2)

/* The ends of each type and what stands next to them. */
static const u64 VALUES[] = {
    0, 1, 2, 5, 7, 9, 48, 57, 58, 127, 128, 200, 255, 256, 1000, 32767, 32768, 65535, 65536, 2147483647ul,
    2147483648ul, 4294967295ul, 4294967296ul, 4294967301ul, 0x100000080ul, 0x7ffffffffffffffful,
    0x8000000000000000ul, 0xfffffffffffffffful, 0xffffffff00000000ul, 0x123456789abcdef0ul,
    0xfedcba9876543210ul, 0xffffffffffffff80ul,
};

static const double NUMBERS[] = {
    0.0, -0.0, 1.0, -1.0, 0.5, 2.0, 3.0, 7.0, -1.25, 100.0, 1e-3, 1e6, 1e300, -1e300, 1e-310, 1e40, 123.456, -9.75,
    __builtin_inf(), -__builtin_inf(), __builtin_nan(""),
};

/* Prints `N A B RESULT LISTED` for the first pair of arguments where the listing gives something else. */
static void compare(int number, u64 (*source)(u64, u64), u64 (*listing)(u64, u64)) {
    const int count = sizeof VALUES / sizeof *VALUES;
    WATCH(number);
    for (int i = 0; i < count * count; i++) {
        const u64 a = VALUES[i / count], b = VALUES[i % count];
        const u64 wanted = source(a, b), found = listing(a, b);
        if (wanted != found) {
            printf("%d %#lx %#lx %#lx %#lx\n", number, a, b, wanted, found);
            break;
        }
    }
    alarm(0);
}

/* The same with two numbers in floating point: a NaN is one whatever its bits are. */
static void compare_numbers(int number, double (*source)(double, double), double (*listing)(double, double)) {
    const int count = sizeof NUMBERS / sizeof *NUMBERS;
    WATCH(number);
    for (int i = 0; i < count * count; i++) {
        const double a = NUMBERS[i / count], b = NUMBERS[i % count];
        const double wanted = source(a, b), found = listing(a, b);
        if (f64_bits(wanted) != f64_bits(found) && !(isnan(wanted) && isnan(found))) {
            printf("%d %g %g %.17g %.17g\n", number, a, b, wanted, found);
            break;
        }
    }
    alarm(0);
}

#if __LDBL_MANT_DIG__ == 64
/* The same with the 80 bits of a `long double`, and a structure with numbers of each type. */
static void compare_extended(int number, long double (*source)(struct numbers *, long double, long double),
                             long double (*listing)(struct numbers *, long double, long double)) {
    const int count = sizeof NUMBERS / sizeof *NUMBERS;
    WATCH(number);
    for (int i = 0; i < count * count; i++) {
        const long double a = NUMBERS[i / count] / 3.0L, b = NUMBERS[i % count];
        struct numbers one, other;
        memset(&one, 0, sizeof one);
        one.f = NUMBERS[(i + 3) % count], one.d = NUMBERS[i * 5 % count], one.e = b * 0.7L;
        one.s = i * 77 - 9000, one.i = i * 99991 - 3000000, one.l = (i - 60l) * 0x123456789abcdl;
        other = one;
        const long double wanted = source(&one, a, b), found = listing(&other, a, b);
        /* The compiler chooses the sign of a NaN. */
        if (isnan(one.f) && isnan(other.f)) other.f = one.f;
        if (isnan(one.d) && isnan(other.d)) other.d = one.d;
        if (isnan(one.e) && isnan(other.e)) memcpy(&other.e, &one.e, 10);
        const int differs = memcmp(&one, &other, sizeof one);
        if ((memcmp(&wanted, &found, 10) && !(isnan(wanted) && isnan(found))) || differs) {
            printf("%d %d %Lg %Lg %.21Lg %.21Lg%s\n", number, i, a, b, wanted, found, differs ? " memory" : "");
            break;
        }
    }
    alarm(0);
}
#endif

/* The same with a structure, whose content afterwards counts, too. */
static void compare_memory(int number, u64 (*source)(struct record *, u64), u64 (*listing)(struct record *, u64)) {
    const int count = sizeof VALUES / sizeof *VALUES;
    WATCH(number);
    for (int i = 0; i < count * 16; i++) {
        struct record one, other;
        u64 state = i % 16;
        for (unsigned at = 0; at < sizeof one; at++) {
            state = state * 6364136223846793005ul + 1442695040888963407ul;
            ((u8 *)&one)[at] = state >> 60 ? state >> 56 : 0;
        }
        other = one;
        const u64 wanted = source(&one, VALUES[i / 16]), found = listing(&other, VALUES[i / 16]);
        const int differs = memcmp(&one, &other, sizeof one);
        if (wanted != found || differs) {
            printf("%d %d %#lx %#lx %#lx%s\n", number, i % 16, VALUES[i / 16], wanted, found, differs ? " memory" : "");
            break;
        }
    }
    alarm(0);
}
