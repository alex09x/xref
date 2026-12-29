# xref - 32-bit code that pushes its arguments early (tests/native_position.rs)
# Copyright (c) 2026 Alexander Panasenko
# Contact: alex@prod.codes
# Author: https://prod.codes/about/
# Project: https://github.com/alex09x/xref
# SPDX-License-Identifier: MIT OR Apache-2.0
.intel_syntax noprefix
.data
.globl var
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
function two
 mov eax, [esp+4]
 sub eax, [esp+8]
 ret
ends two
function three
 mov eax, [esp+4]
 sub eax, [esp+8]
 imul eax, [esp+12]
 ret
ends three
function next
 inc dword ptr [var]
 mov eax, [var]
 ret
ends next
function std2
 mov eax, [esp+4]
 xor eax, [esp+8]
 ret 8
ends std2
# two(next(), x)
function nested
 push dword ptr [esp+4]
 call next
 push eax
 call two
 add esp, 8
 ret
ends nested
# two(next(), var): the load comes before the call
function early
 push dword ptr [var]
 call next
 push eax
 call two
 add esp, 8
 ret
ends early
# two(c ? a : b, x)
function choice
 push dword ptr [esp+4]
 cmp dword ptr [esp+12], 0
 je 1f
 mov eax, 7
 jmp 2f
1: mov eax, [esp+16]
2: push eax
 call two
 add esp, 8
 ret
ends choice
# the same call for two pairs of arguments
function shared
 mov eax, [esp+4]
 test eax, eax
 je 1f
 push 3
 push eax
 jmp 2f
1: push dword ptr [esp+8]
 push 9
2: call two
 add esp, 8
 ret
ends shared
# a store between the push and the call
function between
 push dword ptr [var]
 push 4
 mov dword ptr [var], 77
 call two
 add esp, 8
 ret
ends between
# the caller pops for two calls at once
function late
 push 1
 push dword ptr [esp+8]
 call two
 push eax
 push 2
 push eax
 call three
 add esp, 20
 ret
ends late
# stdcall inside
function inner
 push 11
 push 5
 push dword ptr [esp+12]
 call std2
 push eax
 call two
 add esp, 8
 ret
ends inner
# room for alignment
function aligned
 sub esp, 12
 push edx
 push ecx
 push dword ptr [esp+24]
 push 6
 call two
 add esp, 28
 ret
ends aligned
