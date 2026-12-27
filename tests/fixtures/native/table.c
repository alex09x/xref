/*
 * xref - fixture for calls through a table of functions in an argument register (#528)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

struct api { long (*open)(void); long (*make)(long mode); long (*check)(long id); };
const struct api *api;
__attribute__((noinline)) long prepare(void) {
    long mode = api->open();
    if (!mode) return 0;
    long id = api->make(mode);
    return api->check(id) + 1;
}
static long one(void) { return 1; }
static long same(long x) { return x; }
static const struct api local = { one, same, same };
void _start(void) { api = &local; for (long n = prepare(); n; n--) __asm__ volatile("pause"); for (;;); }
