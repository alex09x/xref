/*
 * XRef - characters stored into a string right after a conditional make-unique call (#407)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 *
 * The shape Free Pascal 3.3 emits for `s[i] := c` on a UnicodeString: the string pointer stays in
 * r12, the make-unique call runs only when the string is shared (reference count other than 1, read
 * in front of the characters), its result replaces the pointer, and the character is stored through
 * r12 after the join. tag(&s, kind) sets s[1..3] to 'a' and s[4] to '1', '2' or '3' by kind.
 * Assembled into an ELF that the tests read; nothing is executed.
 */
.intel_syntax noprefix
.text

.globl make_unique
.type make_unique,@function
make_unique:
    mov rax, [rdi]
    ret
.size make_unique, .-make_unique

/* r12 = the string after making it unique: s is at [rbx]. */
.macro UNIQUE
    mov r12, [rbx]
    test r12, r12
    je 1f
    cmp dword ptr [r12-8], 1
    je 1f
    mov rdi, rbx
    call make_unique
    mov r12, rax
1:
.endm

.globl tag
.type tag,@function
tag:
    push rbx
    push r12
    push r13
    mov rbx, rdi
    mov r13d, esi
    UNIQUE
    mov word ptr [r12], 0x61
    UNIQUE
    mov word ptr [r12+2], 0x61
    UNIQUE
    mov word ptr [r12+4], 0x61
    test r13d, r13d
    jne 2f
    UNIQUE
    mov word ptr [r12+6], 0x31
    jmp 4f
2:
    cmp r13d, 1
    jne 3f
    UNIQUE
    mov word ptr [r12+6], 0x32
    jmp 4f
3:
    UNIQUE
    mov word ptr [r12+6], 0x33
4:
    pop r13
    pop r12
    pop rbx
    ret
.size tag, .-tag

.globl main
.type main,@function
main:
    xor eax, eax
    ret
.size main, .-main

.section .note.GNU-stack,"",@progbits
