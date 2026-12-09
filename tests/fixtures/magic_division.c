/*
 * XRef — division and remainder by constants, as compilers multiply by a magic number (#282)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */
#include <stdio.h>
#include <stdlib.h>

#define NOINLINE __attribute__((noinline))

NOINLINE int div7(int x) { return x / 7; }
NOINLINE int mod6000(int x) { return x % 6000; }
NOINLINE int mod5(int x) { return x % 5; }
NOINLINE int div800(int x) { return x / 800; }
NOINLINE unsigned udiv10(unsigned x) { return x / 10; }
NOINLINE unsigned umod1000(unsigned x) { return x % 1000; }
NOINLINE long ldiv1000(long x) { return x / 1000; }
NOINLINE unsigned long uldiv60(unsigned long x) { return x / 60; }

int main(int argc, char **argv) {
    int x = argc > 1 ? atoi(argv[1]) : 123456;
    printf("%d %d %d %d %u %u %ld %lu\n", div7(x), mod6000(x), mod5(x), div800(x), udiv10(x), umod1000(x),
           ldiv1000(x * 1000L), uldiv60(x * 60UL));
    return 0;
}
