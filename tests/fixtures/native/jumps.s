# xref - tables of jumps in position-independent 32-bit code as GCC writes them (tests/native_position.rs)
# Copyright (c) 2026 Alexander Panasenko
# Contact: alex@prod.codes
# Author: https://prod.codes/about/
# Project: https://github.com/alex09x/xref
# SPDX-License-Identifier: MIT OR Apache-2.0
.intel_syntax noprefix
.data
var: .long 5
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
function thunk.bx
 mov ebx, [esp]
 ret
ends thunk.bx
function thunk.dx
 mov edx, [esp]
 ret
ends thunk.dx
# Leaves edx alone.
function half
 mov eax, [esp+4]
 shr eax, 1
 ret
ends half
# The index is multiplied for another sum, too, and checked behind that.
.section .rodata
.align 4
arms: .long 1f@GOTOFF, 2f@GOTOFF, 3f@GOTOFF
.text
function times
 push ebx
 .cfi_def_cfa_offset 8
 .cfi_offset ebx, -8
 call thunk.bx
 add ebx, offset _GLOBAL_OFFSET_TABLE_
 mov edx, [esp+8]
 lea eax, [edx*4]
 lea ecx, [eax+edx]
 cmp edx, 2
 ja 4f
 mov edx, [ebx+eax+arms@GOTOFF]
 add edx, ebx
 jmp edx
1: add ecx, 10
 jmp 4f
2: imul ecx, ecx, 7
 jmp 4f
3: xor ecx, 5
4: mov eax, ecx
 pop ebx
 .cfi_def_cfa_offset 4
 ret
ends times
# Each way to the table has its own mask, and edx has the address of the global offset table over the call.
.section .rodata
others: .long 5f@GOTOFF, 6f@GOTOFF, 7f@GOTOFF, 8f@GOTOFF
.text
function masked
 call thunk.dx
 add edx, offset _GLOBAL_OFFSET_TABLE_
 mov ecx, [esp+4]
 cmp ecx, 9
 ja 1f
 push ecx
 .cfi_def_cfa_offset 8
 call half
 add esp, 4
 .cfi_def_cfa_offset 4
 and eax, 3
 jmp 2f
1: mov eax, [edx+var@GOTOFF]
 and eax, 3
2: mov ecx, [edx+eax*4+others@GOTOFF]
 add ecx, edx
 jmp ecx
5: mov eax, 11
 ret
6: mov eax, 22
 ret
7: mov eax, 33
 ret
8: mov eax, 44
 ret
ends masked
# Calls itself with the address of the global offset table in edx.
function again
 call thunk.dx
 add edx, offset _GLOBAL_OFFSET_TABLE_
 mov eax, [esp+4]
 test eax, eax
 je 1f
 dec eax
 push eax
 .cfi_def_cfa_offset 8
 call again
 add esp, 4
 .cfi_def_cfa_offset 4
 add eax, 3
 ret
1: mov eax, [edx+var@GOTOFF]
 ret
ends again
# The entry goes to the address itself, which another way through the code has replaced by then.
.section .rodata
last: .long 5f@GOTOFF, 6f@GOTOFF, 7f@GOTOFF
.text
function added
 push ebx
 .cfi_def_cfa_offset 8
 .cfi_offset ebx, -8
 call thunk.bx
 add ebx, offset _GLOBAL_OFFSET_TABLE_
 mov ecx, [esp+8]
 cmp ecx, [ebx+var@GOTOFF]
 jne 4f
 mov eax, ecx
 pop ebx
 .cfi_remember_state
 .cfi_def_cfa_offset 4
 ret
4: .cfi_restore_state
 cmp ecx, 2
 ja 8f
 add ebx, [ebx+ecx*4+last@GOTOFF]
 jmp ebx
5: mov eax, 11
 jmp 9f
6: mov eax, 22
 jmp 9f
7: mov eax, 33
 jmp 9f
8: xor eax, eax
9: pop ebx
 .cfi_def_cfa_offset 4
 ret
ends added
