# xref - x86-64 code that passes a long double with two pushes, and results in xmm0 and eax (tests/native_passed.rs)
# Copyright (c) 2026 Alexander Panasenko
# Contact: alex@prod.codes
# Author: https://prod.codes/about/
# Project: https://github.com/alex09x/xref
# SPDX-License-Identifier: MIT OR Apache-2.0
.intel_syntax noprefix
.data
.globl var
var: .long 5
.section .rodata
three: .float 3
.text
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
# long double pick(int n, long double x, long double y)
function pick
 fld tbyte ptr [rsp+8]
 fld tbyte ptr [rsp+24]
 test edi, edi
 fcmove st, st(1)
 fstp st(1)
 ret
ends pick
# float least(float x, long double y, float z): z stays in xmm1 until the end.
function least
 fld tbyte ptr [rsp+8]
 movss [rsp-12], xmm0
 fld dword ptr [rsp-12]
 fxch
 movaps xmm0, xmm1
 inc dword ptr [var]
 fcomip st, st(1)
 fstp st(0)
 ja 1f
 movss xmm0, [three]
1: ret
ends least
# pick(n, x, 3): the second number is pushed in front of the room for the first one.
function room
 sub rsp, 24
 .cfi_def_cfa_offset 32
 fld dword ptr [three]
 fstp tbyte ptr [rsp]
 push qword ptr [rsp+8]
 push qword ptr [rsp+8]
 sub rsp, 16
 fld tbyte ptr [rsp+64]
 fstp tbyte ptr [rsp]
 call pick
 add rsp, 56
 .cfi_def_cfa_offset 8
 ret
ends room
# least(a, x, b) with two pushes that only make room.
function spare
 fld tbyte ptr [rsp+8]
 push rsi
 push rsi
 fstp tbyte ptr [rsp]
 call least
 pop rdx
 pop rcx
 ret
ends spare
# n + 1 stays in eax over least, whose result nothing reads.
function count
 sub rsp, 24
 .cfi_def_cfa_offset 32
 lea eax, [rdi+1]
 mov [var], eax
 fld1
 fstp tbyte ptr [rsp]
 call least
 add rsp, 24
 .cfi_def_cfa_offset 8
 ret
ends count
# weigh(x, p) = mean(x) * p[1]: the callee can change p[1], which is loaded behind the call.
function mean
 inc dword ptr [var]
 addsd xmm0, xmm0
 ret
ends mean
function weigh
 push rbx
 .cfi_def_cfa_offset 16
 .cfi_offset rbx, -16
 mov rbx, rdi
 call mean
 mulsd xmm0, [rbx+8]
 pop rbx
 .cfi_def_cfa_offset 8
 ret
ends weigh
# x < 4 ? 0 : 0xffff
function mask
 cmp edi, 4
 sbb eax, eax
 not eax
 movzx eax, ax
 add eax, esi
 ret
ends mask
function caller
 sub rsp, 8
 .cfi_def_cfa_offset 16
 call count
 add eax, 2
 add rsp, 8
 .cfi_def_cfa_offset 8
 ret
ends caller
# least(n == 3 ? 3 : (float)*p, x, 0): xorps makes the 0 on both ways to the call.
function none
 cmp edi, 3
 jne 1f
 movss xmm0, [three]
 xorps xmm1, xmm1
 jmp 2f
1: cvtsi2ss xmm0, dword ptr [rsi]
 xorps xmm1, xmm1
2: push qword ptr [rsp+16]
 push qword ptr [rsp+16]
 call least
 pop rdx
 pop rcx
 ret
ends none
function sum
 lea eax, [rdi+rsi]
 ret
ends sum
# *p, or sum(a, b) of 32 bits: the jump to another function has a condition.
function either
 movzx eax, byte ptr [rdx]
 cmp edi, esi
 jb sum
 ret
ends either
# (sum(a, b) ^ a) + (mean(x) > y): one place has a, and then all 16 bytes of the register of y.
function apart
 push rbx
 .cfi_def_cfa_offset 16
 .cfi_offset rbx, -16
 sub rsp, 32
 .cfi_def_cfa_offset 48
 mov [rsp+16], edi
 movsd [rsp], xmm0
 movsd [rsp+8], xmm1
 call sum
 mov ebx, [rsp+16]
 xor ebx, eax
 movsd xmm1, [rsp+8]
 addsd xmm1, xmm1
 movapd [rsp+16], xmm1
 movsd xmm0, [rsp]
 call mean
 xor eax, eax
 ucomisd xmm0, [rsp+16]
 seta al
 add eax, ebx
 add rsp, 32
 .cfi_def_cfa_offset 16
 pop rbx
 .cfi_def_cfa_offset 8
 ret
ends apart
# *p ^ ((long)p | 1l << 44)
function marked
 mov eax, [rdi]
 bts rdi, 44
 xor rax, rdi
 ret
ends marked
# int over(float x): x stays in xmm0.
function over
 xor eax, eax
 ucomiss xmm0, [three]
 seta al
 ret
ends over
# The bits of a float that stays in xmm0 over the call. Then xmm0 has a double.
function stays
 push rbx
 .cfi_def_cfa_offset 16
 .cfi_offset rbx, -16
 mov ebx, 7
 cvtsi2ss xmm0, edx
 cmp edx, 3
 je 1f
 call over
 mov ebx, eax
1: cmp ebx, 1
 jb 2f
 movd ebx, xmm0
2: cvtsi2sd xmm0, ebx
 cmp ebx, 5
 jne 3f
 addsd xmm0, xmm0
3: call mean
 cvttsd2si eax, xmm0
 add eax, ebx
 pop rbx
 .cfi_def_cfa_offset 8
 ret
ends stays
