/* xref - compares the functions of a source with their listings, compiled again (tests/roundtrip.rs,
   scripts/roundtrip.py)
   Copyright (c) 2026 Alexander Panasenko
   Contact: alex@prod.codes
   Author: https://prod.codes/about/
   Project: https://github.com/alex09x/xref
   SPDX-License-Identifier: MIT OR Apache-2.0 */
#include <setjmp.h>
#include <signal.h>
#include <stdio.h>
#include <unistd.h>
typedef unsigned char u8; typedef unsigned short u16; typedef unsigned u32; typedef unsigned long u64;
typedef signed char i8; typedef short i16; typedef int i32; typedef long i64;
typedef u64 unk64; typedef u64 usize; typedef u32 unk32;
typedef unsigned __int128 u128; typedef __int128 i128;

static sigjmp_buf late;
static void rang(int number) { (void)number; siglongjmp(late, 1); }

/* The ends of each type and what stands next to them. */
static const u64 VALUES[] = {
    0, 1, 2, 5, 7, 9, 48, 57, 58, 127, 128, 200, 255, 256, 1000, 32767, 32768, 65535, 65536, 2147483647ul,
    2147483648ul, 4294967295ul, 4294967296ul, 4294967301ul, 0x100000080ul, 0x7ffffffffffffffful,
    0x8000000000000000ul, 0xfffffffffffffffful, 0xffffffff00000000ul, 0x123456789abcdef0ul,
    0xfedcba9876543210ul, 0xffffffffffffff80ul,
};

/* Prints `N A B RESULT LISTED` for the first pair of arguments where the listing gives something else. */
static void compare(int number, u64 (*source)(u64, u64), u64 (*listing)(u64, u64)) {
    static volatile u64 a, b;
    const int count = sizeof VALUES / sizeof *VALUES;
    signal(SIGALRM, rang);
    if (sigsetjmp(late, 1)) {
        printf("%d %#lx %#lx does not end\n", number, a, b);
        return;
    }
    alarm(2);
    for (int i = 0; i < count * count; i++) {
        a = VALUES[i / count];
        b = VALUES[i % count];
        const u64 wanted = source(a, b), found = listing(a, b);
        if (wanted != found) {
            printf("%d %#lx %#lx %#lx %#lx\n", number, a, b, wanted, found);
            break;
        }
    }
    alarm(0);
}
