# xref - x87 code as compilers wrote it before the P6, and what the Microsoft runtime does (tests/native_x87.rs)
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
half: .double 0.5
cw: .short 0x1f32
.text

function greater
    push ebp
    mov ebp, esp
    fld qword ptr [ebp+8]
    fcomp qword ptr [ebp+16]
    fnstsw ax
    test ah, 0x41
    jne 1f
    fld qword ptr [ebp+8]
    jmp 2f
1: fld qword ptr [ebp+16]
2: pop ebp
    ret
ends greater

function equal
    fld qword ptr [esp+4]
    fcomp qword ptr [esp+12]
    fnstsw ax
    test ah, 0x44
    jp 1f
    mov eax, 1
    ret
1: xor eax, eax
    ret
ends equal

function delphi
    fld qword ptr [esp+4]
    fcomp qword ptr [half]
    fnstsw ax
    sahf
    jbe 1f
    mov eax, 1
    ret 8
1: xor eax, eax
    ret 8
ends delphi

function gccold
    fld qword ptr [esp+4]
    fld qword ptr [esp+12]
    fucompp
    fnstsw ax
    and ah, 0x45
    cmp ah, 0x40
    sete al
    movzx eax, al
    ret
ends gccold

function ftol
    push ebp
    mov ebp, esp
    sub esp, 12
    wait
    fnstcw word ptr [ebp-2]
    wait
    mov ax, word ptr [ebp-2]
    or ah, 0x0c
    mov word ptr [ebp-4], ax
    fldcw word ptr [ebp-4]
    fistp qword ptr [ebp-12]
    fldcw word ptr [ebp-2]
    mov eax, dword ptr [ebp-12]
    mov edx, dword ptr [ebp-8]
    leave
    ret
ends ftol

function toint
    fld qword ptr [esp+4]
    fmul qword ptr [half]
    call ftol
    add eax, 3
    ret
ends toint

function cut
    sub esp, 8
    fnstcw [esp]
    fldcw word ptr [cw]
    fld qword ptr [esp+12]
    fistp dword ptr [esp+4]
    fldcw [esp]
    mov eax, [esp+4]
    add esp, 8
    ret
ends cut

function power
    fld qword ptr [esp+12]
    fld qword ptr [esp+4]
    fyl2x
    fld st(0)
    frndint
    fsub st(1), st
    fxch
    f2xm1
    fld1
    faddp
    fscale
    fstp st(1)
    ret
ends power

# The exponent has 64 bits, or is a number of its own.
function scaled
    fild qword ptr [esp+12]
    fld qword ptr [esp+4]
    fscale
    fstp st(1)
    ret
ends scaled

function shifted
    fild dword ptr [esp+12]
    fld qword ptr [esp+4]
    fscale
    fstp st(1)
    ret
ends shifted

function raised
    fld qword ptr [esp+12]
    fld qword ptr [esp+4]
    fscale
    fstp st(1)
    ret
ends raised

function angle
    fld qword ptr [esp+4]
    fsincos
    fpatan
    fptan
    fstp st(0)
    ret
ends angle

function rest
    fld qword ptr [esp+12]
    fld qword ptr [esp+4]
1: fprem
    fnstsw ax
    test ah, 4
    jne 1b
    fstp st(1)
    ret
ends rest

function pushes
    push ecx
    push ecx
    fld qword ptr [esp+12]
    fstp qword ptr [esp]
    call twice
    ret
ends pushes

function twice
    fld qword ptr [esp+4]
    fadd st, st(0)
    ret 8
ends twice

function below
    fld qword ptr [esp+4]
    ftst
    fnstsw ax
    fstp st(0)
    sahf
    sbb eax, eax
    ret
ends below
