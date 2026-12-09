/* XRef - calls of an imported memcpy through its GOT slot (#292).
 * Copyright (c) 2026 Alexander Panasenko. SPDX-License-Identifier: MIT OR Apache-2.0
 *
 * Built with -fno-plt: each call is `call [rip+slot]`. copy_records copies 144, 144 and 256 bytes,
 * copy_key 32. */
#include <string.h>

static char from[512], to[512];
static volatile int sink;

__attribute__((noinline)) void copy_records(void) {
    memcpy(to, from, 144);
    sink += to[1];
    memcpy(to + 144, from, 144);
    sink += to[150];
    memcpy(to + 256, from, 256);
    sink += to[300];
}

__attribute__((noinline)) void copy_key(void) {
    memcpy(to, from + 32, 32);
    sink += to[3];
}

int main(void) {
    copy_records();
    copy_key();
    return sink;
}
