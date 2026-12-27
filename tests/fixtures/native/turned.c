/* xref - conditions that a listing turns around, and arguments of calls (#533 to #537)
   Copyright (c) 2026 Alexander Panasenko
   Contact: alex@prod.codes
   Author: https://prod.codes/about/
   Project: https://github.com/alex09x/xref
   SPDX-License-Identifier: MIT OR Apache-2.0 */
int tries, seen;
__attribute__((noinline)) int ready(int feed) { return ++tries + feed > 3; }
__attribute__((noinline)) void note(int step) { seen += step; }

/* The comparison in front of the `?` must stay as it is when the one behind it turns around. */
__attribute__((noinline)) int check(long ours, long theirs, int kind) {
    long gap = ours - theirs;
    if ((gap < 0 ? -gap : gap) > 5000) goto late;
    note(10);
    if (kind == 5) { note(3); goto out; }
    note(2);
late:
    note(4);
    ready(4);
out:
    note(6);
    return seen;
}

/* With a NaN neither `gap > limit` nor `gap <= limit` holds. */
__attribute__((noinline)) int far(double gap, double limit, int kind) {
    if (gap > limit) goto late;
    note(10);
    if (kind == 5) { note(3); goto out; }
    note(2);
late:
    note(4);
    ready(4);
out:
    note(6);
    return seen;
}

/* A difference is no comparison, whatever stands in its first part. */
__attribute__((noinline)) int pick(long x, long y, long z, long w) {
    if ((x > 5 ? z : w) - y == 1) note(3);
    return seen;
}

/* `cmovge rsi, rdx` can leave the second parameter. */
__attribute__((noinline)) long low(long a, long b, long c) { return (a < 6 ? b : c) + 1; }
