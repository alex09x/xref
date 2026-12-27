# xref - an object that a Free Pascal constructor makes (#469)
# Copyright (c) 2026 Alexander Panasenko
#
# Contact: alex@prod.codes
# Author: https://prod.codes/about/
# Project: https://github.com/alex09x/xref
# SPDX-License-Identifier: MIT OR Apache-2.0

# type TShape = class
#        function Area: Int64; virtual;
#        function Within(Limit: Int64): Boolean; virtual;
#        function Fits(Limit: Int64): Boolean;    begin Result := Within(Limit) end;
#      end;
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
function P$DEMO_$$_TWICE$$INT64      # Free Pascal takes the first free argument register for the table
  push rbx
  mov esi, 1
  mov rdi, offset vmt_TCircle
  call "SYSTEM$_$TOBJECT_$__$$_CREATE$$TOBJECT"
  mov rbx, rax
  mov rdx, qword ptr [rax]
  mov rdi, rax
  call qword ptr [rdx+200]
  add rax, rax
  pop rbx
  ret
finish P$DEMO_$$_TWICE$$INT64

function P$DEMO_$$_COUNTED$$INT64    # rsi and rcx: left over from the arithmetic
  push rbx
  mov esi, 1
  mov rdi, offset vmt_TCircle
  call "SYSTEM$_$TOBJECT_$__$$_CREATE$$TOBJECT"
  mov rcx, qword ptr [calls]
  lea rsi, [rcx+rcx*2]
  add rcx, 1
  mov qword ptr [calls], rcx
  mov qword ptr [total], rsi
  mov rdi, rax
  mov rax, qword ptr [rdi]
  call qword ptr [rax+200]
  pop rbx
  ret
finish P$DEMO_$$_COUNTED$$INT64

function P$DEMO_$$_LIBRARY$INT64$$INT64    # a record of function pointers, not an object
  sub rsp, 8
  mov rax, qword ptr [library]
  call qword ptr [rax+200]
  add rax, 1
  add rsp, 8
  ret
finish P$DEMO_$$_LIBRARY$INT64$$INT64

function P$DEMO$_$TSHAPE_$__$$_FITS$INT64$$BOOLEAN    # hands its argument on to a virtual method (#531)
  push rax
  mov rax, qword ptr [rdi]
  call qword ptr [rax+208]
  test al, al
  setne al
  pop rcx
  ret
finish P$DEMO$_$TSHAPE_$__$$_FITS$INT64$$BOOLEAN

function P$DEMO_$$_TRY$$BOOLEAN
  push rax
  mov esi, 1
  mov rdi, offset vmt_TCircle
  call "SYSTEM$_$TOBJECT_$__$$_CREATE$$TOBJECT"
  mov rdi, rax
  mov esi, 25
  call "P$DEMO$_$TSHAPE_$__$$_FITS$INT64$$BOOLEAN"
  pop rcx
  ret
finish P$DEMO_$$_TRY$$BOOLEAN

function P$DEMO$_$TSHAPE_$__$$_WITHIN$INT64$$BOOLEAN
  cmp qword ptr [rdi+8], rsi
  setle al
  ret
finish P$DEMO$_$TSHAPE_$__$$_WITHIN$INT64$$BOOLEAN

function P$DEMO$_$TSHAPE_$__$$_AFTER$INT64$$BOOLEAN     # hands the argument on behind another call (#559)
  push rbx
  mov rbx, rdi
  call nothing
  mov rdi, rbx
  call "P$DEMO$_$TSHAPE_$__$$_FITS$INT64$$BOOLEAN"
  pop rbx
  ret
finish P$DEMO$_$TSHAPE_$__$$_AFTER$INT64$$BOOLEAN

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
  .quad "P$DEMO$_$\symbol\()_$__$$_AREA$$INT64", "P$DEMO$_$TSHAPE_$__$$_WITHIN$INT64$$BOOLEAN", 0
.endm
class TShape, TSHAPE, 0
class TCircle, TCIRCLE, ref_TShape
class TSquare, TSQUARE, ref_TShape
class TRing, TRING, ref_TCircle

.bss
.balign 8
room: .skip 8
calls: .skip 8
total: .skip 8
library: .skip 8
