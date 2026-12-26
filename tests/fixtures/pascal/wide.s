# xref - accesses wider than one field of a Free Pascal record (#458)
# Copyright (c) 2026 Alexander Panasenko
#
# Contact: alex@prod.codes
# Author: https://prod.codes/about/
# Project: https://github.com/alex09x/xref
# SPDX-License-Identifier: MIT OR Apache-2.0

# type TOrder = record Side, Flags: Word; Count: LongInt; Price, Stop, Limit: Double end;
#      TBook  = class Order: TOrder; procedure Shift; end;
.intel_syntax noprefix
.text
.globl TBook.Shift
.type TBook.Shift,@function
TBook.Shift:
  .cfi_startproc
  lea rdx, [rdi+8]                      # @Order
  mov qword ptr [rdx], 0                # Side := 0; Flags := 0; Count := 0
  movdqu xmm0, xmmword ptr [rdx+16]
  movdqu xmmword ptr [rdx+8], xmm0      # Price := Stop; Stop := Limit
  ret
  .cfi_endproc
.size TBook.Shift, .-TBook.Shift

.section fpc.resources,"a"
  .quad 0

.section .rodata,"a"
.macro shortstring text
  .byte 9f-8f
8: .ascii "\text"
9:
.endm
.macro field offset, type, name         # offset, type, visibility, name, attributes
  .quad \offset, type_\type
  .byte 3
  .quad name_\name, 0
.endm
.irp name, Side, Flags, Count, Price, Stop, Limit, Order, TBook
name_\name: shortstring \name
.endr
.balign 8
type_Word: .byte 1
  shortstring Word
.balign 8
type_LongInt: .byte 1
  shortstring LongInt
.balign 8
type_Double: .byte 4
  shortstring Double

.balign 8
init_TOrder: .byte 13
  shortstring TOrder
  .quad 0, 0
  .long 32
.balign 8
type_TOrder: .byte 13
  shortstring TOrder
  .quad 0, init_TOrder
  .long 32, 0
  .short 6
  field 0, Word, Side
  field 2, Word, Flags
  field 4, LongInt, Count
  field 8, Double, Price
  field 16, Double, Stop
  field 24, Double, Limit

.balign 8
type_TBook: .byte 15
  shortstring TBook
  .quad 0, vmt_TBook, 0
  .short 0
  shortstring main
  .short 0, 0
.balign 8
fields_TBook: .short 0
  .quad 0
  .short 1
  field 8, TOrder, Order
.balign 8
vmt_TBook: .quad 40, -40, 0, name_TBook, 0, 0, fields_TBook, type_TBook, 0, 0, 0, 0, 0
