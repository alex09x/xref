/* XRef - a memory-bound and a compute-bound function, for sampling several events (#285).
 * Copyright (c) 2026 Alexander Panasenko. SPDX-License-Identifier: MIT OR Apache-2.0
 *
 * walk_list follows a random cycle through 256 MiB, so nearly every step misses the caches;
 * mix_numbers runs a chain of multiplies on registers. They alternate until the process is killed. */
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

#define SLOTS (32u << 20)

static uint64_t state = 88172645463325252ull;
static volatile uint64_t sink;

static uint64_t next(void) {
    state ^= state << 13;
    state ^= state >> 7;
    state ^= state << 17;
    return state;
}

__attribute__((noinline)) uint32_t walk_list(const uint32_t *slots, uint32_t at, long steps) {
    for (long i = 0; i < steps; i++) {
        at = slots[at];
    }
    return at;
}

__attribute__((noinline)) uint64_t mix_numbers(uint64_t x, long steps) {
    for (long i = 0; i < steps; i++) {
        x = x * 6364136223846793005ull + 1442695040888963407ull;
    }
    return x;
}

int main(void) {
    uint32_t *slots = malloc(sizeof(uint32_t) * SLOTS);
    if (slots == NULL) {
        return 1;
    }
    for (uint32_t i = 0; i < SLOTS; i++) {
        slots[i] = i;
    }
    /* Sattolo's shuffle: one cycle through every slot. */
    for (uint32_t i = SLOTS - 1; i > 0; i--) {
        uint32_t j = (uint32_t)(next() % i);
        uint32_t t = slots[i];
        slots[i] = slots[j];
        slots[j] = t;
    }
    printf("ready\n");
    fflush(stdout);
    uint32_t at = 0;
    uint64_t x = 1;
    for (;;) {
        at = walk_list(slots, at, 200000);
        x = mix_numbers(x, 20000000);
        sink = at + x;
    }
}
