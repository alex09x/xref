/*
 * XRef — negation, absolute values and double fields for the pseudo-C float tests (#275)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */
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

int main(int argc, char **argv) {
    (void)argv;
    struct quote q = {argc - 2.5, argc + 0.25, argc};
    float v[2] = {(float)argc, argc - 3.5f};
    printf("%.2f %.2f %.2f %.2f\n", negated(&q), magnitude(&q), negated_f(v), magnitude_f(v));
    return 0;
}
