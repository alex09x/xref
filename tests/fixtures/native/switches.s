# xref - x86-64 code that jumps through tables without optimization, and what else needs care (tests/native_position.rs)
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

.data
total: .long 9
.section .rodata
.align 8
places: .quad nine, eight, seven
gaps: .quad 8f, 0, 9f, 0, 10f
steps: .long 3f-steps, 4f-steps, 5f-steps
signs: .long 3, -1, 4, -1
shorts: .short 5, 6, 7, 8
.text

# GCC: the index times 4, then the sum of two registers.
function near
    cmp edi, 2
    ja 6f
    mov eax, edi
    lea rdx, [rax*4]
    lea rax, [rip+steps]
    mov eax, [rdx+rax]
    cdqe
    lea rdx, [rip+steps]
    add rax, rdx
    jmp rax
3:  mov eax, 30
    ret
4:  mov eax, 40
    ret
5:  mov eax, 50
    ret
6:  xor eax, eax
    ret
ends near

# clang: the load and the jump apart.
function wide
    cmp edi, 2
    ja 7f
    mov eax, edi
    mov rax, [rax*8+places]
    jmp rax
nine: mov eax, 9
    ret
eight: mov eax, 8
    ret
seven: mov eax, 7
    ret
7:  xor eax, eax
    ret
ends wide

# Only every second entry can be taken.
function second
    lea eax, [rdi+rdi]
    and eax, 6
    jmp [rax*8+gaps]
8:  mov eax, 80
    ret
9:  mov eax, 90
    ret
10: mov eax, 100
    ret
ends second

# A table of numbers with a sign looks like one of distances.
function sign
    and edi, 3
    lea rax, [rip+signs]
    movsxd rax, dword ptr [rax+rdi*4]
    ret
ends sign

# The index of a table with 2 bytes for each entry is no pointer.
function short
    and edi, 3
    movsx eax, word ptr [rdi+rdi+shorts]
    ret
ends short

function lowest
    mov eax, edi
    neg eax
    jo 1f
    mov eax, 1
    ret
1:  mov eax, 2
    ret
ends lowest

function change
    add dword ptr [total], edi
    mov eax, edi
    ret
ends change

# The load comes behind the call.
function order
    sub rsp, 8
    call change
    xor [total], eax
    add rsp, 8
    xor eax, eax
    ret
ends order

# The upper half of a parameter on the stack.
function upper
    push rbp
    mov rbp, rsp
    mov [rbp-4], edi
    movzx eax, word ptr [rbp-2]
    mov byte ptr [rbp-4], 7
    add eax, [rbp-4]
    pop rbp
    ret
ends upper

function cut
    mov eax, 0xffffffee
    movzx eax, al
    add eax, edi
    ret
ends cut
