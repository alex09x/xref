/* XRef - a hot function removed and an unrelated one added, for profile diff --other (#344).
 * Copyright (c) 2026 Alexander Panasenko. SPDX-License-Identifier: MIT OR Apache-2.0
 *
 * Built plain, old_clone runs beside steady_work. Built with -DREPLACED, old_clone is gone and
 * new_method, different code that shares one constant with it, runs instead. Nothing pairs the two
 * but that constant: the diff lists old_clone as gone and new_method as new, not as a rename.
 *
 * old_copy and new_handler are the same story with two shared 64-bit constants, enough for the code
 * matcher to offer the pair: their symbols name two different functions, so the diff does not pair
 * them either. */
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

__attribute__((noinline)) long old_copy(long key) {
    for (int i = 0; i < 4000; i++) {
        key = ((key ^ 0x1f2e3d4c5b6a7988L) * 0x9e3779b97f4a7c15L) + i;
    }
    return key;
}
#define COPY old_copy
#else
__attribute__((noinline)) long new_method(long key) {
    for (int i = 0; i < 4000; i++) {
        key ^= key >> 7;
        key = key * 0x2545f491 + (key ^ 0x5bd1e995);
    }
    return key;
}
#define HOT new_method

__attribute__((noinline)) long new_handler(long key) {
    for (int i = 0; i < 4000; i++) {
        key = (key + 0x1f2e3d4c5b6a7988L) ^ (key >> 3);
        key *= 0x9e3779b97f4a7c15L;
    }
    return key;
}
#define COPY new_handler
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
        sink += COPY(round);
        sink += steady_work(round);
    }
}
