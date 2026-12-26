# xref - an object that a Free Pascal constructor makes (#469)
# Copyright (c) 2026 Alexander Panasenko
#
# Contact: alex@prod.codes
# Author: https://prod.codes/about/
# Project: https://github.com/alex09x/xref
# SPDX-License-Identifier: MIT OR Apache-2.0

# type TShape = class function Area: Int64; virtual; end;
#      TCircle = class(TShape) function Area: Int64; override; end;
#      TSquare = class(TShape) function Area: Int64; override; end;
#      TRing = class(TCircle) function Area: Int64; override; end;
# function Measure: Int64;  begin Result := TCircle.Create.Area end;
.intel_syntax noprefix
.macro function name
.globl "\name"
.type "\name",@function
.balign 16
"\name":
  .cfi_startproc
.endm
.macro finish name
  .cfi_endproc
.size "\name", .-"\name"
.endm

.text
function P$DEMO_$$_MEASURE$$INT64
  mov esi, 1
  mov rdi, offset vmt_TCircle
  call "SYSTEM$_$TOBJECT_$__$$_CREATE$$TOBJECT"
  mov rdi, rax
  mov rax, qword ptr [rax]
  jmp qword ptr [rax+200]
finish P$DEMO_$$_MEASURE$$INT64

function SYSTEM$_$TOBJECT_$__$$_CREATE$$TOBJECT   # rdi: the class, rsi: 1 to make the object
  mov rax, rdi
  cmp rsi, 1
  jne 1f
  mov rax, offset room
  mov qword ptr [rax], rdi
1: ret
finish SYSTEM$_$TOBJECT_$__$$_CREATE$$TOBJECT

function nothing
  ret
finish nothing

.irp class, TSHAPE, TCIRCLE, TSQUARE, TRING
function P$DEMO$_$\class\()_$__$$_AREA$$INT64
  mov rax, qword ptr [rdi]
  ret
finish P$DEMO$_$\class\()_$__$$_AREA$$INT64
.endr

.section fpc.resources,"a"
  .quad 0

.section .rodata,"a"
.macro shortstring text
  .byte 9f-8f
8: .ascii "\text"
9:
.endm
.macro class name, symbol, parent
.balign 8
name_\name: shortstring \name
.balign 8
rtti_\name: .byte 15
  shortstring \name
  .quad vmt_\name, 0
  .short 0
  shortstring main
  .short 0
.balign 8
ref_\name: .quad vmt_\name
vmt_\name: .quad 8, -8, \parent, name_\name, 0, 0, 0, rtti_\name, 0, 0, 0, 0
  .rept 13                              # the virtual methods of TObject
  .quad nothing
  .endr
  .quad "P$DEMO$_$\symbol\()_$__$$_AREA$$INT64", 0
.endm
class TShape, TSHAPE, 0
class TCircle, TCIRCLE, ref_TShape
class TSquare, TSQUARE, ref_TShape
class TRing, TRING, ref_TCircle

.bss
.balign 8
room: .skip 8
