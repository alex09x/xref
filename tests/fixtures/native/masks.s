# xref - constants that the code reads through a register (tests/native_simd.rs)
# Copyright (c) 2026 Alexander Panasenko
# Contact: alex@prod.codes
# Author: https://prod.codes/about/
# Project: https://github.com/alex09x/xref
# SPDX-License-Identifier: MIT OR Apache-2.0
.intel_syntax noprefix

.macro function name
    .globl \name
    .type \name, @function
\name:
    .cfi_startproc
.endm
.macro ends name
    .cfi_endproc
    .size \name, .-\name
.endm

.section .rodata
.p2align 4
absolute: .quad 0x7fffffffffffffff, 0x7fffffffffffffff
table: .double 0.5, 2.0, 1.25, 3.0

.text
# abs(x) < 0.5, as Free Pascal writes it.
function small
    lea rdx, [rip + absolute]
    andpd xmm0, [rdx]
    lea rdx, [rip + table]
    xor eax, eax
    comisd xmm0, [rdx]
    setb al
    ret
ends small

# The mask comes into a register in front of the loop.
function sizes
    lea rdx, [rip + absolute]
    movapd xmm2, [rdx]
    xorpd xmm0, xmm0
1:  movsd xmm1, [rdi]
    andpd xmm1, xmm2
    addsd xmm0, xmm1
    add rdi, 8
    dec rsi
    jne 1b
    ret
ends sizes

# The register goes on through the table: no constant is right for all passes.
function total
    lea rdx, [rip + table]
    xorpd xmm0, xmm0
    mov ecx, 4
1:  addsd xmm0, [rdx]
    add rdx, 8
    dec ecx
    jne 1b
    ret
ends total

# The third number of the table.
function third
    lea rdx, [rip + table]
    mulsd xmm0, [rdx + 16]
    ret
ends third
