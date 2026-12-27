# xref - the fixture listings.x86_64.elf: instructions in the order of other compilers
# Copyright (c) 2026 Alexander Panasenko
#
# Contact: alex@prod.codes
# Author: https://prod.codes/about/
# Project: https://github.com/alex09x/xref
# SPDX-License-Identifier: MIT OR Apache-2.0
#
# #485, #491, #493, #500 and #520.
.intel_syntax noprefix
.text

.globl copy
.type copy,@function
copy:                          # *to = *from; to->kind = 8;   a record of 56 bytes
  .cfi_startproc
  mov rax, rdi
  mov ecx, 14
  rep movsd
  mov dword ptr [rax], 8
  ret
  .cfi_endproc
.size copy, .-copy

.globl keep
.type keep,@function
keep:                          # copies a record of 28 bytes
  .cfi_startproc
  mov ecx, 3
  rep movsq
  movsd
  ret
  .cfi_endproc
.size keep, .-keep

.globl succ
.type succ,@function
succ:
  .cfi_startproc
  lea rax, [rdi+1]
  ret
  .cfi_endproc
.size succ, .-succ

.globl both
.type both,@function
both:                          # return succ(a) + succ(b), with the frame of Free Pascal
  .cfi_startproc
  push rbp
  mov rbp, rsp
  lea rsp, [rsp-16]
  mov [rbp-16], rbx
  mov [rbp-8], r12
  mov rbx, rsi
  call succ
  mov r12, rax
  mov rdi, rbx
  call succ
  add rax, r12
  mov rbx, [rbp-16]
  mov r12, [rbp-8]
  mov rsp, rbp
  pop rbp
  ret
  .cfi_endproc
.size both, .-both

.globl clear
.type clear,@function
clear:                          # add(a); add(b); c->value = 0;   with the pushes in the order of GCC
  .cfi_startproc
  push r12
  mov r12, rdx
  push rbp
  mov rbp, rsi
  push rbx
  mov rbx, rdi
  call add
  mov rdi, rbp
  call add
  mov qword ptr [r12+16], 0
  pop rbx
  pop rbp
  pop r12
  ret
  .cfi_endproc
.size clear, .-clear

.globl change
.type change,@function
change:
  .cfi_startproc
  mov rax, [rip+target]
  mov qword ptr [rax], 7
  ret
  .cfi_endproc
.size change, .-change

.globl measure
.type measure,@function
measure:                          # target = &a; change(); return a;
  .cfi_startproc
  sub rsp, 24
  mov [rsp], rdi
  mov [rip+target], rsp
  call change
  mov rax, [rsp]
  add rsp, 24
  ret
  .cfi_endproc
.size measure, .-measure

.globl trace
.type trace,@function
trace:                          # if (0) log_kind(kind); if (kind == 2 || 0) ring();
  .cfi_startproc
  push rbx
  mov ebx, edi
  xor ecx, ecx
  test cl, cl
  je 1f
  call log_kind
  1:
  cmp ebx, 2
  je 2f
  xor ecx, ecx
  test cl, cl
  je 3f
  2:
  call ring
  3:
  pop rbx
  ret
  .cfi_endproc
.size trace, .-trace

.globl lock
.type lock,@function
lock:                          # takes its lock in rcx and keeps rdi and rsi for the caller
  .cfi_startproc
  push rdi
  push rsi
  mov rdi, rcx
  mov esi, 1
  call log_kind
  pop rsi
  pop rdi
  ret
  .cfi_endproc
.size lock, .-lock

.globl guarded
.type guarded,@function
guarded:                       # lock(c); return a + b;   with a and b in rsi and rdi over the call
  .cfi_startproc
  mov rcx, rdx
  mov rax, rsi
  mov rsi, rdi
  mov rdi, rax
  call lock
  lea rax, [rsi+rdi]
  ret
  .cfi_endproc
.size guarded, .-guarded

.globl log_kind
.type log_kind,@function
log_kind:
  .cfi_startproc
  mov [rip+kind], edi
  ret
  .cfi_endproc
.size log_kind, .-log_kind

.globl seventh
.type seventh,@function
seventh:                       # return the argument that stands on the stack
  .cfi_startproc
  mov rax, [rsp+8]
  ret
  .cfi_endproc
.size seventh, .-seventh

.globl reset_if
.type reset_if,@function
reset_if:                      # if (a) seventh_argument = 0; return seventh(seventh_argument);
  .cfi_startproc
  test edi, edi
  je .Lkeep
  mov qword ptr [rsp+8], 0
.Lkeep:
  jmp seventh
  .cfi_endproc
.size reset_if, .-reset_if

.globl reset
.type reset,@function
reset:                         # return seventh(0);
  .cfi_startproc
  mov qword ptr [rsp+8], 0
  jmp seventh
  .cfi_endproc
.size reset, .-reset

.globl letter
.type letter,@function
letter:                        # the same, for a byte
  .cfi_startproc
  movzx eax, byte ptr [rsp+8]
  ret
  .cfi_endproc
.size letter, .-letter

.globl reset_letter
.type reset_letter,@function
reset_letter:                  # return letter('x');
  .cfi_startproc
  mov byte ptr [rsp+8], 120
  jmp letter
  .cfi_endproc
.size reset_letter, .-reset_letter

.globl graphs
.type graphs,@function
graphs:                        # for (n = 0; (u8)(s[n] - 32) <= 94; n++); return n;
  .cfi_startproc
  xor eax, eax
.Lnext:
  movzx ecx, byte ptr [rdi+rax]
  add cl, 224
  cmp cl, 94
  ja .Lend
  inc rax
  jmp .Lnext
.Lend:
  ret
  .cfi_endproc
.size graphs, .-graphs

.globl digit
.type digit,@function
digit:                         # return (u32)(*s - 48) > 9 ? -1 : *s - 48;   with char *s
  .cfi_startproc
  movsx eax, byte ptr [rdi]
  sub eax, 48
  cmp eax, 9
  ja .Lnone
  ret
.Lnone:
  mov eax, -1
  ret
  .cfi_endproc
.size digit, .-digit

.globl digit_test
.type digit_test,@function
digit_test:                    # if ((u32)(*s - 48) > 9) kind = 1; return 0;
  .cfi_startproc
  movsx eax, byte ptr [rdi]
  sub eax, 48
  cmp eax, 9
  jbe .Lsame
  mov dword ptr [rip+kind], 1
.Lsame:
  xor eax, eax
  ret
  .cfi_endproc
.size digit_test, .-digit_test

.globl number
.type number,@function
number:                        # the same, for 32 bits
  .cfi_startproc
  mov eax, [rsp+8]
  ret
  .cfi_endproc
.size number, .-number

.globl first_byte
.type first_byte,@function
first_byte:                    # *(char *)&seventh_argument = 1; return number(seventh_argument);
  .cfi_startproc
  mov byte ptr [rsp+8], 1
  jmp number
  .cfi_endproc
.size first_byte, .-first_byte

.bss
target: .quad 0
kind: .long 0
