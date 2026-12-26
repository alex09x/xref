# xref - published fields of Free Pascal classes with their types (#462)
# Copyright (c) 2026 Alexander Panasenko
#
# Contact: alex@prod.codes
# Author: https://prod.codes/about/
# Project: https://github.com/alex09x/xref
# SPDX-License-Identifier: MIT OR Apache-2.0

# type TLabel    = class Caption: LongInt end;
#      TButton   = class Kind: LongInt end;
#      TMainForm = class published Title: TLabel; Ok: TButton; function Click: LongInt; end;
# Default: the tables of Free Pascal 3.3, with extended field tables. FPC32=1: those of 3.2.
.intel_syntax noprefix
.text
.globl TMainForm.Click
.type TMainForm.Click,@function
TMainForm.Click:                       # Result := Title.Caption
  .cfi_startproc
  mov rax, qword ptr [rdi+8]
  mov eax, dword ptr [rax+8]
  ret
  .cfi_endproc
.size TMainForm.Click, .-TMainForm.Click

.section fpc.resources,"a"
  .quad 0

.section .rodata,"a"
.macro shortstring text
  .byte 9f-8f
8: .ascii "\text"
9:
.endm
.macro extended count                  # the extended field table: a count, then the fields
.ifndef FPC32
  .short \count
.endif
.endm
.macro field offset, type, name        # offset, type, visibility, name, attributes
.ifndef FPC32
  .quad \offset, info_\type
  .byte 3
  .quad name_\name, 0
.endif
.endm
.macro class name, size, fields        # type information, VMT, and a reference to each
.balign 8
rtti_\name: .byte 15
  shortstring \name
.ifndef FPC32
  .quad 0
.endif
  .quad vmt_\name, 0
  .short 0
  shortstring main
  .short 0, 0
.balign 8
vmt_\name: .quad \size, -\size, 0, name_\name, 0, 0, \fields, rtti_\name, 0, 0, 0, 0, 0
ref_\name: .quad vmt_\name
info_\name: .quad rtti_\name
.endm

.irp name, Caption, Kind, Title, Ok, TLabel, TButton, TMainForm
name_\name: shortstring \name
.endr
.balign 8
rtti_LongInt: .byte 1
  shortstring LongInt
.balign 8
info_LongInt: .quad rtti_LongInt

fields_TLabel: .short 0
  .quad 0
  extended 1
  field 8, LongInt, Caption
fields_TButton: .short 0
  .quad 0
  extended 1
  field 8, LongInt, Kind
class TLabel, 16, fields_TLabel
class TButton, 16, fields_TButton

class_table: .short 2
  .quad ref_TLabel, ref_TButton
fields_TMainForm: .short 2             # the published fields: offset, class (from 1), name
  .quad class_table
  .quad 8
  .short 1
  shortstring Title
  .quad 16
  .short 2
  shortstring Ok
  extended 2
  field 8, TLabel, Title
  field 16, TButton, Ok
class TMainForm, 24, fields_TMainForm
