/* XRef - a 32-bit x86 program for the i386 input tests (#349): a call chain, a function that
 * names a string, a table of function pointers, a stdcall and a fastcall function and, in the PE
 * build, a function imported from a DLL. Built as PE32 and as ELF32 by build.sh. Never run by the
 * tests.
 * Copyright (c) 2026 Alexander Panasenko. SPDX-License-Identifier: MIT OR Apache-2.0 */
#define NOINLINE __attribute__((noinline))

#ifdef _WIN32
__declspec(dllimport) int scale_by(int value, int factor);
#define EXPORT __declspec(dllexport)
#else
NOINLINE static int scale_by(int value, int factor) { return value * factor + 1; }
#define EXPORT
#endif

static volatile int sink;
static const char *volatile message;

NOINLINE int add_one(int x) { sink = x; return x + 1; }
NOINLINE int twice(int x) { sink = x; return x * 2; }
NOINLINE int negate(int x) { sink = x; return -x; }

typedef int (*handler)(int);
static handler const handlers[3] = {add_one, twice, negate};

NOINLINE void announce(int value) {
    message = "i386 fixture ready";
    sink = value;
}

EXPORT NOINLINE int dispatch(int which, int value) {
    int result = handlers[which % 3](value);
    announce(result);
    return scale_by(result, 3);
}

/* The callee pops its two stack arguments: `ret 8`. */
NOINLINE int __attribute__((stdcall)) weigh(int mass, int scale) { sink = mass; return mass * 5 + scale; }

/* `ecx` and `edx`, then the stack: the callee pops `ret 4`. */
NOINLINE int __attribute__((fastcall)) blend(int left, int right, int extra) {
    sink = extra;
    return left - right * extra;
}

NOINLINE int run(void) { return dispatch(sink, 41) + weigh(sink, 7) + blend(sink, 2, 9); }

int mainCRTStartup(void) { return run(); }
