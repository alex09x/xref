# xref - 32-bit code in the shapes that GCC gives it (tests/native_position.rs)
# Copyright (c) 2026 Alexander Panasenko
# Contact: alex@prod.codes
# Author: https://prod.codes/about/
# Project: https://github.com/alex09x/xref
# SPDX-License-Identifier: MIT OR Apache-2.0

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

.data
number: .long 5
bytes: .byte 3
.section .rodata
.align 4
distances: .long zero@GOTOFF, one@GOTOFF, two@GOTOFF
addresses: .long ten, eleven, twelve
.text

function thunk
    movl (%esp), %ebx
    ret
ends thunk

# The arms of a switch, counted from the global offset table.
function apart
    pushl %ebx
    call thunk
1:  addl $_GLOBAL_OFFSET_TABLE_+(.-1b), %ebx
    movl 8(%esp), %eax
    cmpl $2, %eax
    ja 2f
    movl distances@GOTOFF(%ebx,%eax,4), %ecx
    addl %ebx, %ecx
    movl %ecx, %edx
    jmp *%edx
zero: movl number@GOTOFF(%ebx), %eax
    popl %ebx
    ret
one: movl $11, %eax
    popl %ebx
    ret
two: movl $22, %eax
    popl %ebx
    ret
2:  movl $-1, %eax
    popl %ebx
    ret
ends apart

# The index is multiplied first, as without optimization.
function slow
    movl 4(%esp), %eax
    cmpl $2, %eax
    ja 2f
    shll $2, %eax
    movl addresses(%eax), %eax
    jmp *%eax
ten: movl $10, %eax
    ret
eleven: movl $11, %eax
    ret
twelve: movl $12, %eax
    ret
2:  xorl %eax, %eax
    ret
ends slow

# A function of one file takes its arguments in eax and edx.
function inner
    leal (%eax,%eax,2), %eax
    subl %edx, %eax
    ret
ends inner

# `push edx` aligns the stack. It is no argument, and `inner` returns no 64 bits.
function outer
    pushl %edx
    pushl %edx
    movl 12(%esp), %eax
    movl 16(%esp), %edx
    call inner
    pushl %edx
    pushl %eax
    call twice
    addl $16, %esp
    ret
ends outer

function twice
    movl 4(%esp), %eax
    addl %eax, %eax
    ret
ends twice

# The frame belongs to one way through the function.
function late
    cmpl $50, number
    jbe 1f
    pushl %ebp
    movl number, %ecx
    movl %esp, %ebp
    movl 8(%ebp), %eax
    addl 12(%ebp), %eax
    imull %ecx, %eax
    popl %ebp
    ret
1:  movl number, %eax
    ret
ends late

# `sbb ecx, ecx` and `or eax, -1` need nothing that the registers had.
function anew
    movl 4(%esp), %eax
    cmpl %eax, number
    sbbl %ecx, %ecx
    andl $6, %ecx
    orl $-1, %eax
    addl %ecx, %eax
    ret
ends anew

# Two blocks leave the flags for one condition.
function joined
    movl 4(%esp), %eax
    movl 8(%esp), %ecx
    movl $3, %edx
    testl %eax, %eax
    je 1f
    cmpl $10, %ecx
    jmp 2f
1:  cmpl %ecx, number
2:  cmovbl %ecx, %edx
    movl %edx, %eax
    ret
ends joined
