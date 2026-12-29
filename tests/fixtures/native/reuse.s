# xref - 32-bit code with a second use for a place, a register or the flags (tests/native_passed.rs)
# Copyright (c) 2026 Alexander Panasenko
# Contact: alex@prod.codes
# Author: https://prod.codes/about/
# Project: https://github.com/alex09x/xref
# SPDX-License-Identifier: MIT OR Apache-2.0
.intel_syntax noprefix
.data
.globl var
var: .long 5
hook: .long 0
.section .rodata
arms: .long 1f, 2f, 3f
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
function two
 mov eax, [esp+4]
 sub eax, [esp+8]
 ret
ends two
function next
 inc dword ptr [var]
 mov eax, [var]
 ret
ends next
function real
 fld qword ptr [esp+4]
 fmul dword ptr [esp+12]
 ret
ends real
# two(next(), 7) - two(1, 7) with the result of next stored for the call.
function once
 sub esp, 12
 call next
 mov [esp], eax
 mov dword ptr [esp+4], 7
 call two
 add esp, 12
 ret
ends once
# Neither register changes in two.
function turned
 push ebx
 .cfi_def_cfa_offset 8
 .cfi_offset ebx, -8
 mov ebx, [esp+8]
 mov ecx, [esp+12]
 xchg ecx, ebx
 push 5
 push 1
 call two
 add esp, 8
 sub eax, ebx
 imul eax, ecx
 pop ebx
 .cfi_def_cfa_offset 4
 ret
ends turned
# The register of the index gets something else in front of the jump.
function jump
 mov edx, [esp+4]
 mov ecx, edx
 cmp edx, 2
 ja 3f
 mov eax, [edx*4+arms]
 mov edx, [var]
 jmp eax
1: lea eax, [ecx+1]
 ret
2: lea eax, [ecx+ecx*2]
 ret
3: lea eax, [edx+9]
 ret
ends jump
# (int)real(x, y): esp moves between the store of the control word and its load.
function cut
 sub esp, 28
 .cfi_def_cfa_offset 32
 fnstcw [esp+14]
 movzx eax, word ptr [esp+14]
 or ah, 12
 mov [esp+12], ax
 push dword ptr [esp+40]
 push dword ptr [esp+40]
 push dword ptr [esp+40]
 call real
 fldcw [esp+24]
 fistp dword ptr [esp+20]
 fldcw [esp+26]
 add esp, 12
 mov eax, [esp+8]
 add esp, 28
 .cfi_def_cfa_offset 4
 ret
ends cut
# hook(3) + x: x stands right behind the argument, and the function reads it again.
function saved
 sub esp, 12
 .cfi_def_cfa_offset 16
 mov eax, [esp+16]
 mov [esp+4], eax
 mov dword ptr [esp], 3
 call dword ptr [hook]
 add eax, [esp+4]
 add esp, 12
 .cfi_def_cfa_offset 4
 ret
ends saved
# x + y > a unsigned: the sum is an int in the place of a double.
function less
 sub esp, 12
 .cfi_def_cfa_offset 16
 fld qword ptr [esp+16]
 fadd st, st(0)
 fstp qword ptr [esp]
 fld qword ptr [esp]
 fistp dword ptr [esp+8]
 mov eax, [esp+24]
 mov [esp], eax
 mov ecx, [esp+28]
 add ecx, [esp]
 cmp ecx, [esp+8]
 seta al
 movzx eax, al
 add esp, 12
 .cfi_def_cfa_offset 4
 ret
ends less
