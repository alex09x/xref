/* XRef - a PE32+ x86-64 program for the PE input tests (#277): functions with unwind entries, an
 * imported function, an export, a table of function pointers and strings. Never run by the tests.
 * Copyright (c) 2026 Alexander Panasenko. SPDX-License-Identifier: MIT OR Apache-2.0 */
#define NOINLINE __attribute__((noinline))

__declspec(dllimport) int scale_by(int value, int factor);

static volatile int sink;

NOINLINE int add_one(int x) { sink = x; return x + 1; }
NOINLINE int twice(int x) { sink = x; return x * 2; }
NOINLINE int negate(int x) { sink = x; return -x; }

typedef int (*handler)(int);
static handler const handlers[3] = {add_one, twice, negate};

const char *const messages[2] = {"pe fixture ready", "pe fixture failed"};

__declspec(dllexport) NOINLINE int dispatch(int which, int value) {
    int result = handlers[which % 3](value);
    sink = (int)messages[result < 0][0];
    return scale_by(result, 3);
}

int mainCRTStartup(void) { return dispatch(sink, 41); }
