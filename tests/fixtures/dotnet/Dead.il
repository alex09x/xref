// xref - the .NET fixture Dead.dll: instructions that never run (#460)
// Copyright (c) 2026 Alexander Panasenko
//
// Contact: alex@prod.codes
// Author: https://prod.codes/about/
// Project: https://github.com/alex09x/xref
// SPDX-License-Identifier: MIT OR Apache-2.0
//
// Each method starts with a call that nothing reaches, and it would leave a value on the stack.

.assembly extern mscorlib {}
.assembly Dead {}
.module Dead.dll
.class public T extends [mscorlib]System.Object
{
  .method static int32 Seven() cil managed { ldc.i4.7 ret }

  // state 1 prints A and goes to state 0, which returns
  .method static void One() cil managed
  {
    .maxstack 2
    .locals init (int32 V_0)
        br.s L
        call int32 T::Seven()          // never runs
    L:  ldc.i4.1
        br.s X
    A:  ldstr "A"
        call void [mscorlib]System.Console::WriteLine(string)
        ldc.i4.0
        br.s X
    X:  stloc.0
        ldloc.0
        switch (E, A)
    E:  ret
  }

  // the same with the first state behind A
  .method static void Two() cil managed
  {
    .maxstack 2
    .locals init (int32 V_0)
        br.s L
        call int32 T::Seven()          // never runs
    L:  br.s S
    A:  ldstr "A"
        call void [mscorlib]System.Console::WriteLine(string)
        ldc.i4.0
        br.s X
    S:  ldc.i4.1
        br.s X
    X:  stloc.0
        ldloc.0
        switch (E, A)
    E:  ret
  }

  .method static void Main() cil managed
  {
    call void T::One()
    call void T::Two()
    ret
  }
}
