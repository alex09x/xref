# XRef - x86-64 code linked at a fixed address that names its globals by absolute operands (#445)
# Copyright (c) 2026 Alexander Panasenko
# Contact: alex@prod.codes
# Author: https://prod.codes/about/
# Project: https://github.com/alex09x/xref
# SPDX-License-Identifier: MIT OR Apache-2.0
.intel_syntax noprefix
.text
.globl _start
.type _start,@function
_start:
  .cfi_startproc
  call reader
  call writer
  mov rdi, offset reader
  call element
  mov eax, 60
  xor edi, edi
  syscall
  .cfi_endproc
.size _start, .-_start

.globl reader
.type reader,@function
reader:
  .cfi_startproc
  cmp byte ptr [flag], 0
  jne 1f
  movabs al, byte ptr [flag]
  mov ecx, dword ptr [counter]
1: ret
  .cfi_endproc
.size reader, .-reader

.globl writer
.type writer,@function
writer:
  .cfi_startproc
  mov dword ptr [counter], 5
  movabs dword ptr [counter], eax
  add dword ptr [counter], 1
  mov rsi, offset counter
  ret
  .cfi_endproc
.size writer, .-writer

.globl element
.type element,@function
element:
  .cfi_startproc
  mov eax, dword ptr [rdi*4 + table]
  mov dword ptr [rbx + table], eax
  lea rdx, [table]
  ret
  .cfi_endproc
.size element, .-element

.data
.globl flag
.type flag,@object
flag: .byte 1
.size flag, 1
.balign 4
.globl counter
.type counter,@object
counter: .long 7
.size counter, 4
.globl table
.type table,@object
table: .long 1, 2, 3, 4
.size table, 16
