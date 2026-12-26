// XRef - .NET fixture: a local loaded on the stack and overwritten before its value is used (#447)
// Copyright (c) 2026 Alexander Panasenko
// Contact: alex@prod.codes
// Author: https://prod.codes/about/
// Project: https://github.com/alex09x/xref
// SPDX-License-Identifier: MIT OR Apache-2.0
//
// C# never leaves an old value of a local on the stack; obfuscators do. M(3) is 3 * 255 + 3 = 768.

.assembly extern mscorlib {}
.assembly Stack {}
.module Stack.dll

.class public auto ansi Stack extends [mscorlib]System.Object
{
  .field static int32 seed

  .method public static int32 M(int32 a) cil managed
  {
    .maxstack 4
    .locals init (int32 V_0, int32 V_1)
    ldarg.0
    stloc.0
    ldloc.0
    ldc.i4 255
    stloc.0
    dup
    stloc.1
    ldloc.0
    mul
    ldloc.1
    add
    ret
  }

  // The value of the argument waits below a condition and both of its arms.
  .method public static int32 Joined(int32 a, bool flag) cil managed
  {
    .maxstack 3
    ldarg.0
    ldc.i4.7
    starg.s a
    ldarg.1
    brtrue.s ONE
    ldc.i4.2
    br.s DONE
  ONE:
    ldc.i4.1
  DONE:
    sub
    ldarg.0
    mul
    ret
  }

  // A call that stores the static field runs while its old value waits.
  .method public static int32 Called() cil managed
  {
    .maxstack 2
    ldsfld int32 Stack::seed
    call void Stack::Advance()
    ldsfld int32 Stack::seed
    sub
    ret
  }

  .method public static void Advance() cil managed
  {
    .maxstack 2
    ldsfld int32 Stack::seed
    ldc.i4.1
    add
    stsfld int32 Stack::seed
    ret
  }
}
