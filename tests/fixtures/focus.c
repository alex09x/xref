/* XRef - a program for profile report --of, --by caller and --exclude (#288, #289, #290).
 * Copyright (c) 2026 Alexander Panasenko. SPDX-License-Identifier: MIT OR Apache-2.0
 *
 * scan inlines lookup_small and lookup_large on two of its lines; compare_left and compare_right
 * both call the C library's memcmp; hash_block is called from path_one and path_two; verify_state
 * is a pass the measured path does not need. They run in turn until the process is killed. */
#include <stdio.h>
#include <string.h>

static char left[1 << 16], right[1 << 16];
static volatile long sink;

static inline __attribute__((always_inline)) long lookup_small(long key) {
    for (int i = 0; i < 4000; i++) {
        key = key * 31 + i;
    }
    return key;
}

static inline __attribute__((always_inline)) long lookup_large(long key) {
    for (int i = 0; i < 12000; i++) {
        key = key * 17 + i;
    }
    return key;
}

__attribute__((noinline)) long scan(long key) {
    long found = lookup_small(key);
    found += lookup_large(key ^ found);
    return found;
}

__attribute__((noinline)) int compare_left(void) {
    /* + 1: not a tail call, so compare_left stays on the stack under memcmp. */
    return memcmp(left, right, sizeof left) + 1;
}

__attribute__((noinline)) int compare_right(void) {
    return memcmp(right, left, sizeof right) + 1;
}

__attribute__((noinline)) long hash_block(long key) {
    for (int i = 0; i < 8000; i++) {
        key ^= key * 7 + i;
    }
    return key;
}

__attribute__((noinline)) long path_one(long key) {
    return hash_block(key) + 1;
}

__attribute__((noinline)) long path_two(long key) {
    return hash_block(key) + 2;
}

__attribute__((noinline)) long verify_state(long key) {
    for (int i = 0; i < 12000; i++) {
        key = key * 3 + i;
    }
    return key;
}

int main(void) {
    printf("ready\n");
    fflush(stdout);
    for (long round = 0;; round++) {
        sink += scan(round);
        sink += compare_left() + compare_right();
        sink += path_one(round) + path_two(round);
        sink += verify_state(round);
    }
}
