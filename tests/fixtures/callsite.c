/* XRef - two inlined helpers copy with memcpy from one outer function (#286).
 * Copyright (c) 2026 Alexander Panasenko. SPDX-License-Identifier: MIT OR Apache-2.0
 *
 * Built with -O2 -g -U_FORTIFY_SOURCE -fno-builtin, so each helper calls memcpy with its length in edx:
 * copy_header 144 bytes, copy_record 256. callsite ROUNDS [wait]: with a second argument it prints
 * "ready" and waits for a byte on stdin before copying. */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

static char source[4096], target[8192];
static volatile long sink;

static inline __attribute__((always_inline)) void copy_header(char *to, const char *from) {
    memcpy(to, from, 144);
}

static inline __attribute__((always_inline)) void copy_record(char *to, const char *from) {
    memcpy(to, from, 256);
}

__attribute__((noinline)) void pump(long rounds) {
    for (long i = 0; i < rounds; i++) {
        copy_header(target + (i & 1023), source);
        copy_record(target + 4096 + (i & 1023), source + 512);
        sink += target[i & 4095];
    }
}

int main(int argc, char **argv) {
    long rounds = argc > 1 ? atol(argv[1]) : 1000;
    char byte;
    if (argc > 2) {
        printf("ready\n");
        fflush(stdout);
        if (read(0, &byte, 1) != 1) {
            return 1;
        }
    }
    pump(rounds);
    return 0;
}
