/* XRef - a program whose allocator has mimalloc's API, linked into it (#291).
 * Copyright (c) 2026 Alexander Panasenko. SPDX-License-Identifier: MIT OR Apache-2.0
 *
 * mi_malloc_aligned, mi_realloc_aligned and mi_free stand for mimalloc's entry points (they call
 * the C library underneath). fill_buffers grows buffers through them and counts the bytes and calls
 * it asks for; the program prints "ready", waits for a line, runs fill_buffers, prints
 * "counted BYTES CALLS" and waits for another line. */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

__attribute__((noinline)) void *mi_malloc_aligned(size_t size, size_t alignment) {
    (void)alignment;
    return malloc(size);
}

__attribute__((noinline)) void *mi_realloc_aligned(void *block, size_t size, size_t alignment) {
    (void)alignment;
    return realloc(block, size);
}

__attribute__((noinline)) void mi_free(void *block) {
    free(block);
}

static unsigned long long bytes, calls;

__attribute__((noinline)) void fill_buffers(int rounds) {
    for (int round = 0; round < rounds; round++) {
        size_t size = 64;
        char *buffer = mi_malloc_aligned(size, 16);
        bytes += size;
        calls += 1;
        for (int step = 0; step < 6; step++) {
            size *= 2;
            buffer = mi_realloc_aligned(buffer, size, 16);
            bytes += size;
            calls += 1;
            memset(buffer, round, size);
        }
        mi_free(buffer);
        /* Paced below the kernel's perf sample rate, so no probe hit is throttled. */
        usleep(1000);
    }
}

int main(void) {
    char line[16];
    printf("ready\n");
    fflush(stdout);
    if (fgets(line, sizeof line, stdin) == NULL) {
        return 1;
    }
    fill_buffers(300);
    printf("counted %llu %llu\n", bytes, calls);
    fflush(stdout);
    (void)fgets(line, sizeof line, stdin);
    return 0;
}
