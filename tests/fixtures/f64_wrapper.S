/* XRef - a double returned through call;ret wrappers (#279). Assembled into an ELF, never run.
 * Copyright (c) 2026 Alexander Panasenko. SPDX-License-Identifier: MIT OR Apache-2.0 */
.section .rodata
.p2align 4
.Labs_mask:
    .quad 0x7fffffffffffffff, 0x7fffffffffffffff
.Lone:
    .double 1.0

.text
/* |x| + 1.0, with rax holding the mask's address first: rax is a scratch register. */
.globl compose
.type compose,@function
compose:
.cfi_startproc
    lea .Labs_mask(%rip), %rax
    andpd (%rax), %xmm0
    addsd .Lone(%rip), %xmm0
    ret
.cfi_endproc

/* compose(x) after another call, returned as compose left it in xmm0. */
.globl through
.type through,@function
through:
.cfi_startproc
    push %rbx
    .cfi_adjust_cfa_offset 8
    movq %xmm0, %rbx
    call prepare
    movq %rbx, %xmm0
    call compose
    pop %rbx
    .cfi_adjust_cfa_offset -8
    ret
.cfi_endproc

/* An integer helper: its rax result is not the wrapper's. */
.globl prepare
.type prepare,@function
prepare:
.cfi_startproc
    mov $7, %eax
    ret
.cfi_endproc

/* Two wrappers deep: outer(x) is through(x). */
.globl outer
.type outer,@function
outer:
.cfi_startproc
    sub $8, %rsp
    .cfi_adjust_cfa_offset 8
    call through
    add $8, %rsp
    .cfi_adjust_cfa_offset -8
    ret
.cfi_endproc

/* *out = outer(x): the caller reads the double the chain returns. */
.globl keep
.type keep,@function
keep:
.cfi_startproc
    push %rbx
    .cfi_adjust_cfa_offset 8
    mov %rdi, %rbx
    call outer
    movsd %xmm0, (%rbx)
    pop %rbx
    .cfi_adjust_cfa_offset -8
    ret
.cfi_endproc
