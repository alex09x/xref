# xref - arm64: joined conditions, shifted indexes, the order of values, pair loads and registers of
#        parameters that take other values (#538, #546 to #548, #552, #556)
# Copyright (c) 2026 Alexander Panasenko
# Contact: alex@prod.codes
# Author: https://prod.codes/about/
# Project: https://github.com/alex09x/xref
# SPDX-License-Identifier: MIT OR Apache-2.0
.macro function name
.globl \name
.type \name, %function
.balign 4
\name:
  .cfi_startproc
.endm
.macro finish name
  .cfi_endproc
.size \name, .-\name
.endm
.text
function note
  str w0, [x3]
  ret
finish note

function either                  // do { w0 = *x3++; } while (w0 != 0 && (w1 == w0 || w2 == 2));
  stp x29, x30, [sp, #-16]!
1: ldr w0, [x3], #4
  cbz w0, 2f
  cmp w1, w0
  ccmp w2, #2, #4, ne
  b.eq 1b
2: mov w0, #2
  bl note
  mov w0, #3
  bl note
  ldp x29, x30, [sp], #16
  ret
finish either

function index                   // an index that is extended and shifted
  ldr w3, [x0, w1, sxtw #2]
  add x4, x0, w3, sxth #1
  add x0, x4, w2, uxtb #2
  ret
finish index

function order                   // the sum of w11 reads w10 before the block writes it
  and w9, w1, #0x7
  add w8, w0, #0xa
  add w10, w9, w0
1: add w11, w8, w8, lsl #1
  sub w10, w10, #0x1
  add w8, w10, w11
  cbnz w10, 1b
  mov w0, w8
  ret
finish order

function pair                    // the first register of the pair has the address
  ldp x0, x1, [x0]
  add x0, x0, x1
  ret
finish pair

function turned                  // ror, extr, bics and bfi
  ror w2, w0, #5
  extr x3, x1, x0, #7
  bics w4, w2, w1
  cset w4, ne
  bfi w4, w1, #8, #8
  eor x0, x3, x4
  ret
finish turned

function reused                  // x0 takes 64 bits behind the last read of w0
  mov w8, w0
  mov x0, #0x100000001
1: add x0, x0, x0, lsl #1
  subs w8, w8, #1
  b.ne 1b
  ret
finish reused

function changed                 // w1 has another value between the comparison and the one that reads it
  and w9, w0, #7
  mov w10, w2
  cmp w1, #10
  add w1, w9, w10
  add w10, w9, #1
  csel x0, x0, x2, lt
  add x0, x0, x10
  add x0, x0, w1, uxtw
  ret
finish changed

function added                   // the upper half of a sum of 128 bits has the carry of the lower one
  adds x0, x0, x2
  adc x1, x1, x3
  subs x4, x0, x4
  sbc x5, x1, xzr
  eor x0, x4, x5
  ret
finish added

.arch armv8.3-a
function taken                   // a signed pointer is the pointer
  adrp x16, note
  add x16, x16, :lo12:note
  mov w0, #2
  paciza x16
  mov x3, x16
  b note
finish taken
