# XRef - the RTTI Free Pascal 3.3 writes for records, a global record and an interface thunk (#450)
# Copyright (c) 2026 Alexander Panasenko
# Contact: alex@prod.codes
# Author: https://prod.codes/about/
# Project: https://github.com/alex09x/xref
# SPDX-License-Identifier: MIT OR Apache-2.0
#
# Free Pascal 3.2 has no extended RTTI, and 3.3 is not released: this is what its compiler emits,
# written by hand. The program is
#   type TServer = record Host: UnicodeString; Port: LongInt; end;
#        TConfig = record Enabled: Boolean; Server: TServer; Limit: LongInt; end;
#   var Config: TConfig;
.intel_syntax noprefix

.macro function name
.globl \name
.type \name,@function
.balign 16
\name:
  .cfi_startproc
.endm
.macro finish name
  .cfi_endproc
.size \name, .-\name
.endm

.text
function _start
  call init
  call check
  call finalize
  mov eax, 60
  xor edi, edi
  syscall
finish _start

function init
  mov rsi, offset init_config
  mov rdi, offset config
  call fpc_initialize
  ret
finish init

function finalize
  mov rsi, offset init_config
  mov rdi, offset config
  call fpc_finalize
  ret
finish finalize

function fpc_initialize
  mov qword ptr [rdi+8], 0
  ret
finish fpc_initialize

function fpc_finalize
  mov qword ptr [rdi+8], 0
  ret
finish fpc_finalize

function check
  cmp byte ptr [config], 0
  je 1f
  mov eax, dword ptr [config+16]
  mov dword ptr [config+24], eax
  mov rdi, offset config+8
  call connect
1: ret
finish check

function connect
  mov rax, qword ptr [rdi]
  add eax, dword ptr [rdi+8]
  ret
finish connect

function TService.Run
  mov eax, dword ptr [rdi+16]
  ret
finish TService.Run

# The entry of the interface's method table: no symbol, no unwind entry.
.balign 16
.Lthunk:
  sub rdi, 0x18
  jmp TService.Run
.balign 16, 0

.section fpc.resources,"a"
  .quad 0

.section .rodata,"a"
.balign 8
type_string: .byte 24, 13
  .ascii "UnicodeString"
.balign 8
type_boolean: .byte 18, 7
  .ascii "Boolean"
.balign 8
type_longint: .byte 1, 7
  .ascii "LongInt"
.balign 8
name_host: .byte 4
  .ascii "Host"
name_port: .byte 4
  .ascii "Port"
name_enabled: .byte 7
  .ascii "Enabled"
name_server: .byte 6
  .ascii "Server"
name_limit: .byte 5
  .ascii "Limit"

# offset, type, flags, name, attribute table
.macro field offset, type, name
  .quad \offset, \type
  .byte 3
  .quad \name, 0
.endm

.balign 8
init_server: .byte 13, 7
  .ascii "TServer"
  .quad 0, 0
  .long 16
.balign 8
type_server: .byte 13, 7
  .ascii "TServer"
  .quad 0, init_server
  .long 16, 1
  .quad type_string, 0
  .short 2
  field 0, type_string, name_host
  field 8, type_longint, name_port

.balign 8
init_config: .byte 13, 7
  .ascii "TConfig"
  .quad 0, 0
  .long 32
.balign 8
type_config: .byte 13, 7
  .ascii "TConfig"
  .quad 0, init_config
  .long 32, 1
  .quad type_server, 8
  .short 3
  field 0, type_boolean, name_enabled
  field 8, type_server, name_server
  field 24, type_longint, name_limit

.balign 8
interface_table: .quad .Lthunk

.bss
.balign 16
config: .skip 32
