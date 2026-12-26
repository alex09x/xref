# xref - a generic Free Pascal class and the classes around it (#474)
# Copyright (c) 2026 Alexander Panasenko
#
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
  mov eax, 60
  xor edi, edi
  syscall
  .cfi_endproc
.size _start, .-_start
.globl sort
.type sort,@function
sort:
  .cfi_startproc
  ret
  .cfi_endproc
.size sort, .-sort
.section fpc.resources,"a"
  .quad 0
.section .rodata,"a"
.macro shortstring text
  .byte 9f-8f
8: .ascii "\text"
9:
.endm
# internal: the name the RTTI has, the compiler's own one for an instance of a generic class
.macro class label, name, internal, parent
.balign 8
name_\label: shortstring "\name"
.balign 8
rtti_\label: .byte 15
  shortstring "\internal"
  .quad 0, vmt_\label, 0
  .short 0
  shortstring "Lists.Main"
  .short 0, 0
.balign 8
ref_\label: .quad vmt_\label
vmt_\label: .quad 16, -16, \parent, name_\label, 0, 0, 0, rtti_\label, 0, 0, 0, 0, sort, 0
.endm
class base, "TBase", "TBase", 0
class list, "TList<System.LongInt>", "TList$1$CRC5A3C21F7", ref_base
class items, "TItems", "TItems", ref_list
