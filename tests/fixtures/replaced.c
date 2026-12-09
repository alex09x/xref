/* XRef - a hot function removed and an unrelated one added, for profile diff --other (#344).
 * Copyright (c) 2026 Alexander Panasenko. SPDX-License-Identifier: MIT OR Apache-2.0
 *
 * Built plain, old_clone runs beside steady_work. Built with -DREPLACED, old_clone is gone and
 * new_method, different code that shares one constant with it, runs instead. Nothing pairs the two
 * but that constant: the diff lists old_clone as gone and new_method as new, not as a rename. */
#include <stdio.h>

static volatile long sink;

#ifndef REPLACED
__attribute__((noinline)) long old_clone(long key) {
    for (int i = 0; i < 4000; i++) {
        key = (key * 31 + i) ^ 0x5bd1e995;
    }
    return key;
}
#define HOT old_clone
#else
__attribute__((noinline)) long new_method(long key) {
    for (int i = 0; i < 4000; i++) {
        key ^= key >> 7;
        key = key * 0x2545f491 + (key ^ 0x5bd1e995);
    }
    return key;
}
#define HOT new_method
#endif

__attribute__((noinline)) long steady_work(long key) {
    for (int i = 0; i < 4000; i++) {
        key = key * 17 + i;
    }
    return key;
}

int main(void) {
    printf("ready\n");
    fflush(stdout);
    for (long round = 0;; round++) {
        sink += HOT(round);
        sink += steady_work(round);
    }
}
