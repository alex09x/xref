/*
 * XRef — negation, absolute values and double fields for the pseudo-C float tests (#275, #398)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */
#include <emmintrin.h>
#include <math.h>
#include <stdio.h>

struct quote {
    double price;
    double scale;
    int limit;
};

__attribute__((noinline)) double negated(const struct quote *q) {
    return -q->price * q->scale;
}

__attribute__((noinline)) double magnitude(const struct quote *q) {
    return fabs(q->price) * q->scale;
}

__attribute__((noinline)) float negated_f(const float *v) {
    return -v[1];
}

__attribute__((noinline)) float magnitude_f(const float *v) {
    return fabsf(v[1]) * 2.0f;
}

/* Delphi negates with the integer `pxor` and keeps its mask in the code after the instruction,
 * inside the function's range. */
__attribute__((noinline)) double negated_in_code(const struct quote *q) {
    double result;
    __asm__("movsd (%1), %%xmm6\n\t"
            "pxor 2f(%%rip), %%xmm6\n\t"
            "movsd %%xmm6, %0\n\t"
            "jmp 3f\n\t"
            ".p2align 4\n"
            "2: .quad 0x8000000000000000, 0\n"
            "3:\n\t"
            : "=m"(result)
            : "r"(q)
            : "xmm6");
    return result * q->scale;
}

__attribute__((noinline)) void rounded(const struct quote *q, long *out) {
    // `cvtsd2si`: rounds as MXCSR says, to nearest even by default.
    *out = _mm_cvtsd_si64(_mm_set_sd(q->price * q->scale));
}

int main(int argc, char **argv) {
    (void)argv;
    struct quote q = {argc - 2.5, argc + 0.25, argc};
    float v[2] = {(float)argc, argc - 3.5f};
    long whole = 0;
    rounded(&q, &whole);
    printf("%.2f %.2f %.2f %.2f %.2f %ld\n", negated(&q), magnitude(&q), negated_f(v), magnitude_f(v),
           negated_in_code(&q), whole);
    return 0;
}
