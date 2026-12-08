/*
 * XRef — a C program read with its DWARF and without .symtab (#274)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */
#include <stdio.h>

struct box {
    double scale;
    int limit;
};

__attribute__((noinline)) static double circle_area(const struct box *b, double r) {
    return r * r * 3.14159 * b->scale;
}

__attribute__((noinline)) double signed_scale(const struct box *b, double v) {
    if (v > b->limit) {
        return -v * b->scale;
    }
    return v * b->scale;
}

int main(int argc, char **argv) {
    (void)argv;
    struct box b = {argc + 0.5, argc * 3};
    printf("%.2f %.2f\n", circle_area(&b, argc), signed_scale(&b, argc - 7.25));
    return 0;
}
