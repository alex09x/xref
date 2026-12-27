# xref - fixture for doubles that movq loads, stores and copies (#526)
# Copyright (c) 2026 Alexander Panasenko
# Contact: alex@prod.codes
# Author: https://prod.codes/about/
# Project: https://github.com/alex09x/xref
# SPDX-License-Identifier: MIT OR Apache-2.0

.intel_syntax noprefix
.text
.globl sum
.type sum,@function
sum:                                   # double sum(double x, double y)
  .cfi_startproc
  addsd xmm0, xmm1
  ret
  .cfi_endproc
.size sum, .-sum

.globl total
.type total,@function
total:                                 # double total(const struct point *p)
  .cfi_startproc
  movsd xmm0, qword ptr [rdi]
  movq xmm1, qword ptr [rdi+8]
  call sum
  addsd xmm0, xmm0
  ret
  .cfi_endproc
.size total, .-total

.globl put
.type put,@function
put:                                   # void put(struct point *p, double x, double y)
  .cfi_startproc
  movsd qword ptr [rdi], xmm0
  movq qword ptr [rdi+8], xmm1
  ret
  .cfi_endproc
.size put, .-put

.globl keep
.type keep,@function
keep:                                  # void keep(struct point *to, const struct point *from): to->y = from->y
  .cfi_startproc
  movq xmm0, qword ptr [rsi+8]
  movq qword ptr [rdi+8], xmm0
  ret
  .cfi_endproc
.size keep, .-keep
