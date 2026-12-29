# xref - x86-64 code that passes a long double with two pushes, and results in xmm0 and eax (tests/native_passed.rs)
# Copyright (c) 2026 Alexander Panasenko
# Contact: alex@prod.codes
# Author: https://prod.codes/about/
# Project: https://github.com/alex09x/xref
# SPDX-License-Identifier: MIT OR Apache-2.0
.intel_syntax noprefix
.data
.globl var
.type var, @object
.size var, 4
var: .long 5
.section .rodata
three: .float 3
bytes: .byte 9, 8, 7, 6, 5, 4, 3, 0
numbers: .ascii "abcd\0ef\0gh\0\0ijk\0lmn\0"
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
# v / 11 and more: a >> 7 is one of three values of v, and several ways lead to each of the last labels.
function share
 cmp edx, 1
 je 1f
 cmp edx, 2
 je 2f
 mov ecx, 255
 cmp edx, 3
 je 3f
 mov r8d, edx
 jmp 4f
1: mov ecx, esi
 mov r8d, 5
 cmp esi, 9
 ja 4f
 jmp 3f
2: mov ecx, edi
 shr ecx, 7
3: mov r8d, 3
4: mov eax, ecx
 mov edx, 0xba2e8ba3
 imul rax, rdx
 shr rax, 35
 lea edx, [rax+rax*4]
 lea eax, [rax+rdx*2]
 mov edx, ecx
 sub edx, eax
 cmp edx, 7
 ja 5f
 add [var], edx
 lea edi, [rdx+rcx]
 call sum
 xor eax, r8d
 jmp 6f
5: mov eax, [var]
 imul eax, ecx
 mov [var], eax
 mov edi, r8d
 call sum
6: add eax, [var]
 mov edx, [var]
 shl edx, 3
 xor eax, edx
 mov [var], eax
 ret
ends share
# switch (k) { case 0: v = x >> 7; break; case 1: v /= 11; break; case 2: v += 9; break; case 3: v ^= 77; } return v + k;
.section .rodata
.align 8
arms: .quad 1f, 2f, 3f, 4f
.text
function level
 mov ecx, edx
 cmp esi, 3
 ja 5f
 mov eax, esi
 jmp qword ptr [rax*8+arms]
1: mov ecx, edi
 shr ecx, 7
 jmp 5f
2: mov eax, ecx
 mov edx, 0xba2e8ba3
 imul rax, rdx
 shr rax, 35
 mov ecx, eax
 jmp 5f
3: add ecx, 9
 jmp 5f
4: xor ecx, 77
5: lea eax, [rcx+rsi]
 ret
ends level
# n < 8 && (n = p[0], var < sum(k, n)) ? p[1] : ..: p[1] comes into the register of the argument in front of the jump.
function again
 push rbx
 .cfi_def_cfa_offset 16
 .cfi_offset rbx, -16
 mov rbx, rsi
 mov r9d, [rsi]
 cmp edi, 7
 ja 1f
 mov esi, r9d
 call sum
 cmp [var], eax
 mov r9d, [rbx+4]
 jb 1f
 add r9d, 3
1: mov eax, r9d
 pop rbx
 .cfi_def_cfa_offset 8
 ret
ends again
# (long)var * 1000 with the sign of var
function signed
 movsxd rax, dword ptr [var]
 imul rax, rax, 1000
 ret
ends signed
# 0xf5 >> 7: the shift is one of 8 bits.
function shifted
 mov eax, 0xfffffff5
 shr al, 7
 movzx eax, al
 ret
ends shifted
# p = p[1] when p is not 0, and p * 2 + *(long *)q
function doubled
 mov rax, rdi
 test rax, rax
 je 1f
 mov rax, [rax+8]
1: mov rcx, rax
 shl rcx, 1
 add rcx, [rsi]
 mov rax, rcx
 ret
ends doubled
# table[n % 7] with n in the register of the address
function wrapped
 mov ecx, edi
 mov eax, ecx
 imul rax, rax, 0x24924925
 shr rax, 32
 mov edx, ecx
 sub edx, eax
 shr edx, 1
 add edx, eax
 shr edx, 2
 imul eax, edx, 7
 neg rax
 movzx eax, byte ptr [rcx+rax+bytes]
 ret
ends wrapped
# var += (a << 10 ? *p : 9) as bytes: the jump looks at all 32 bits.
function tested
 mov eax, edi
 shl eax, 10
 jne 1f
 mov al, 9
 jmp 2f
1: mov al, [rsi]
2: add byte ptr [var], al
 mov eax, 5
 ret
ends tested
# *p + ((a < b ? (int)p : b) | var)
function joined
 mov eax, [rdi]
 cmp esi, edx
 cmovae edi, edx
 or edi, [var]
 add eax, edi
 ret
ends joined
# n < 5 ? (byte of numbers[n]) + *(bytes + n) : *q, with n in the register of q. The numbers look like a text.
function picked
 lea rcx, [rip+numbers]
 lea rdx, [rip+bytes]
 lea rax, [rsi+8]
 cmp edi, 5
 jae 1f
 mov eax, edi
 movzx esi, byte ptr [rcx+rax*4]
 movzx eax, byte ptr [rdx+rax]
 add eax, esi
 ret
1: mov eax, [rax]
 ret
ends picked
# The bits of a float, in a block behind a call that returns a double.
function far
 push rbx
 .cfi_def_cfa_offset 16
 .cfi_offset rbx, -16
 mov ebx, 7
 cvtsi2ss xmm0, edx
 cmp edx, 3
 je 2f
1: cvtss2sd xmm0, xmm0
 cmp ebx, 5
 je 3f
 addsd xmm0, xmm0
3: call mean
 cvttsd2si eax, xmm0
 add eax, ebx
 pop rbx
 .cfi_remember_state
 .cfi_def_cfa_offset 8
 ret
2: .cfi_restore_state
 movd ebx, xmm0
 jmp 1b
ends far
.section .rodata
.balign 4
ways: .long 2f-ways, 3f-ways, 4f-ways, 5f-ways
.text
# for (; n; n--) switch (kind & 3): the place of the arm is loaded in front of the loop (#617).
function turns
 mov eax, edx
 test esi, esi
 je 6f
 and edi, 3
 lea rcx, [rip+ways]
 movsxd r8, [rcx+rdi*4]
 add r8, rcx
1: jmp r8
2: add eax, 9
 jmp 5f
3: xor eax, esi
 jmp 5f
4: lea eax, [rax+rax*2]
5: dec esi
 jne 1b
6: ret
ends turns
# if (a != b) { a = a < b ? a : 11; b = c + 255; }: b changes between the comparison and the end of the assignment (#624).
function limit
 mov r8d, edi
 mov r9d, edx
 cmp r8d, r9d
 je 1f
 mov eax, 11
 cmovb eax, r8d
 movsx r9d, si
 add r9d, 255
 mov r8d, eax
1: mov eax, r8d
 imul eax, r9d
 ret
ends limit
