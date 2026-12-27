// xref - fixture for arm64 comparisons whose operands change before the branch (#530)
// Copyright (c) 2026 Alexander Panasenko
// Contact: alex@prod.codes
// Author: https://prod.codes/about/
// Project: https://github.com/alex09x/xref
// SPDX-License-Identifier: MIT OR Apache-2.0

.text
.globl flagged
.type flagged,%function
flagged:                       // int flagged(int c): found = c - 48 <= 9; return found ? kind : c
  .cfi_startproc
  sub w8, w0, #48
  cmp w8, #9
  cset w8, ls
  b.hi 1f
  mov w0, w8
  ret
1:
  mov w0, #7
  ret
  .cfi_endproc
.size flagged, .-flagged

.globl countdown
.type countdown,%function
countdown:                     // do { *p++ = 0; } while (--n);
  .cfi_startproc
1:
  str wzr, [x0], #4
  subs w1, w1, #1
  b.ne 1b
  ret
  .cfi_endproc
.size countdown, .-countdown

.globl last
.type last,%function
last:                          // if (n-- == 1) *p = n; return n;
  .cfi_startproc
  subs w1, w1, #1
  b.hi 1f
  str w1, [x0]
1:
  mov w0, w1
  ret
  .cfi_endproc
.size last, .-last

.globl swap
.type swap,%function
swap:                          // old = *p; *p = v; return old == 5 ? 1 : 2;
  .cfi_startproc
  ldr w8, [x0]
  cmp w8, #5
  str w1, [x0]
  mov w8, #1
  cinc w0, w8, ne
  ret
  .cfi_endproc
.size swap, .-swap

.globl steps
.type steps,%function
steps:                         // while (n -= 1) *p++ = 0;   with cbnz
  .cfi_startproc
1:
  str wzr, [x0], #4
  sub w1, w1, #1
  cbnz w1, 1b
  ret
  .cfi_endproc
.size steps, .-steps

.globl both
.type both,%function
both:                          // old = n; n -= 1; if (p) p[0] = old; return old + n;
  .cfi_startproc
  mov w8, w1
  sub w1, w1, #1
  cbz x0, 1f
  str w8, [x0]
1:
  add w0, w8, w1
  ret
  .cfi_endproc
.size both, .-both

.globl pick
.type pick,%function
pick:                          // r = a < 5 ? b : 7; a = b + 1; return r * a;
  .cfi_startproc
  cmp w0, #5
  mov w8, #7
  csel w8, w1, w8, lo
  add w0, w1, #1
  cbz x2, 1f
  str w0, [x2]
1:
  mul w0, w8, w0
  ret
  .cfi_endproc
.size pick, .-pick

.globl chain
.type chain,%function
chain:                         // if (a == 1 && b == 2) with a changed in between
  .cfi_startproc
  cmp w0, #1
  ccmp w1, #2, #0, eq
  add w0, w0, #3
  add w1, w1, #4
  b.ne 1f
  str w0, [x2]
1:
  add w0, w0, w1
  ret
  .cfi_endproc
.size chain, .-chain

.globl replaced
.type replaced,%function
replaced:                      // r = n - 1; r = 5; return n == 1 ? r : *p;
  .cfi_startproc
  subs w1, w1, #1
  mov w1, #5
  b.ne 1f
  mov w0, w1
  ret
1:
  ldr w0, [x0]
  ret
  .cfi_endproc
.size replaced, .-replaced

.globl below
.type below,%function
below:                         // old = *p; *p = 0; return old < 0 ? 1 : 2;   with int *p
  .cfi_startproc
  ldr w8, [x0]
  cmp w8, #0
  str wzr, [x0]
  mov w8, #1
  cinc w0, w8, ge
  ret
  .cfi_endproc
.size below, .-below

.globl slots
.type slots,%function
slots:                         // int v = a; old = v; v = b; return old == 0 ? v : 3;
  .cfi_startproc
  sub sp, sp, #16
  str w0, [sp, #12]
  ldr w8, [sp, #12]
  cmp w8, #0
  str w1, [sp, #12]
  ldr w9, [sp, #12]
  mov w8, #3
  csel w0, w9, w8, eq
  add sp, sp, #16
  ret
  .cfi_endproc
.size slots, .-slots

.globl moved
.type moved,%function
moved:                         // old = p[0]; p[0] = a; p[1] = old;
  .cfi_startproc
  ldr w8, [x0]
  stp w1, w8, [x0]
  ret
  .cfi_endproc
.size moved, .-moved
