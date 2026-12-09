/* XRef - a program with known instruction counts for the live stat tests (#284).
 * Copyright (c) 2026 Alexander Panasenko. SPDX-License-Identifier: MIT OR Apache-2.0
 *
 * stat_loop MAIN WORKER: prints "ready", waits for a byte on stdin, then starts a thread that runs
 * WORKER iterations while the main thread runs MAIN iterations. Each iteration is three
 * instructions (dec, nop, jnz), so the main thread runs 3 * MAIN instructions in the loop. */
#include <pthread.h>
#include <stdio.h>
#include <stdlib.h>
#include <unistd.h>

static void spin(long n) {
    if (n > 0) {
        __asm__ volatile("1: dec %0\n\tnop\n\tjnz 1b" : "+r"(n) : : "cc");
    }
}

static void *worker(void *arg) {
    spin((long)arg);
    return NULL;
}

int main(int argc, char **argv) {
    if (argc != 3) {
        return 2;
    }
    long main_n = atol(argv[1]), worker_n = atol(argv[2]);
    char byte;
    printf("ready\n");
    fflush(stdout);
    if (read(0, &byte, 1) != 1) {
        return 1;
    }
    pthread_t thread;
    if (worker_n > 0 && pthread_create(&thread, NULL, worker, (void *)worker_n) != 0) {
        return 1;
    }
    spin(main_n);
    if (worker_n > 0) {
        pthread_join(thread, NULL);
    }
    return 0;
}
