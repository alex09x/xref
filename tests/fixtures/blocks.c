/* XRef - a run of labelled blocks for profile diff --windows-before/--windows-after (#315).
 * Copyright (c) 2026 Alexander Panasenko. SPDX-License-Identifier: MIT OR Apache-2.0
 *
 * Each block does common_work, then early_work for the first SWITCH heights and late_work after,
 * and logs its height and span on CLOCK_MONOTONIC, the clock `live profile` records on. Built with
 * -DFASTER, common_work does half the work: in the same time that build covers more blocks, so
 * more of the late ones, and a diff by time from the start mixes that change of workload in. */
#include <stdio.h>
#include <time.h>

#ifdef FASTER
#define COMMON 10000000L
#else
#define COMMON 20000000L
#endif
#define PHASE 10000000L
#define SWITCH 40

static volatile long sink;

static long now_ns(void) {
    struct timespec now;
    clock_gettime(CLOCK_MONOTONIC, &now);
    return now.tv_sec * 1000000000L + now.tv_nsec;
}

__attribute__((noinline)) long common_work(long key) {
    for (long i = 0; i < COMMON; i++) {
        key = key * 31 + i;
    }
    return key;
}

__attribute__((noinline)) long early_work(long key) {
    for (long i = 0; i < PHASE; i++) {
        key = key * 17 + i;
    }
    return key;
}

__attribute__((noinline)) long late_work(long key) {
    for (long i = 0; i < PHASE; i++) {
        key = key * 13 + i;
    }
    return key;
}

int main(void) {
    setvbuf(stdout, NULL, _IOLBF, 0);
    printf("ready\n");
    for (long height = 0;; height++) {
        long start = now_ns();
        sink += common_work(height);
        sink += height < SWITCH ? early_work(height) : late_work(height);
        printf("block height=%ld start_ns=%ld end_ns=%ld\n", height, start, now_ns());
    }
}
