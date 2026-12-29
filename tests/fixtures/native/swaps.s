# xref - registers that change places, and values in parts of registers (tests/native_x87.rs, #579 to #584)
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

.text
function quiet
    mulsd xmm0, xmm0
    ret
ends quiet

function kept
    movapd xmm3, xmm0
    movapd xmm0, xmm1
    call quiet
    addsd xmm0, xmm3
    ret
ends kept

function wide_byte
    movsx si, sil
    cmp si, 0xff
    seta al
    movzx eax, al
    ret
ends wide_byte

function through_copy
    mov rax, rdi
1:  mov rcx, rax
    cmp dword ptr [rax], 0
    je 2f
    mov [rcx + 8], esi
    mov [rcx + 12], esi
2:  add rax, 16
    dec edx
    jne 1b
    ret
ends through_copy

function short_sign
    movsx r8w, sil
    mov ecx, r8d
    cmp r8w, di
    jae 1f
    mov [rdx], edi
1:  mov eax, ecx
    add eax, r8d
    movzx eax, ax
    ret
ends short_sign

function clear_low
    mov eax, esi
    mov al, 0
    add eax, [rdi]
    ret
ends clear_low

function clear_low2
    mov eax, esi
    xor al, al
    add eax, [rdi]
    ret
ends clear_low2

function single
    cvtsd2ss xmm1, xmm1
    ucomisd xmm0, xmm0
    jp 1f
    movd eax, xmm1
    ret
1: xor eax, eax
    ret
ends single

function through
    cvtss2sd xmm2, xmm0
    movq rax, xmm2
    movq xmm0, rax
    call quiet
    ret
ends through

function swapped
    test edx, edx
    je 1f
    xchg rdi, rsi
1:  mov rax, [rdi]
    ret
ends swapped

function in_loop
    lea rdx, [rip + mask]
    xorpd xmm0, xmm0
2:  movsd xmm1, [rdi]
    andpd xmm1, [rdx]
    addsd xmm0, xmm1
    add rdi, 8
    dec rsi
    jne 2b
    ret
ends in_loop

function by_number
    mov edx, offset mask
    andpd xmm0, [rdx]
    ret
ends by_number

function or_high
    mov eax, edi
    or ah, 0xc
    ret
ends or_high

function put_high
    mov eax, edi
    mov ecx, esi
    mov ah, cl
    ret
ends put_high

function no_number
    pxor xmm0, xmm0
    divss xmm0, xmm0
    ret
ends no_number

function twice_tested
    cmp edi, esi
    jae 1f
    mov eax, 1
    ret
    nop dword ptr [rax + rax]
1:  jbe 2f
    mov eax, 2
    ret
2:  mov eax, 3
    ret
ends twice_tested

function features
    push rbx
    mov eax, 1
    cpuid
    mov eax, ecx
    and eax, 0x100000
    pop rbx
    ret
ends features

.section .rodata
.p2align 4
mask: .quad 0x7fffffffffffffff, 0x7fffffffffffffff
