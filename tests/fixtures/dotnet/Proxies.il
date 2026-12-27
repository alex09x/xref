// xref - proxy stubs behind a jump over dead code (#514)
// Copyright (c) 2026 Alexander Panasenko
// Contact: alex@prod.codes
// Author: https://prod.codes/about/
// Project: https://github.com/alex09x/xref
// SPDX-License-Identifier: MIT OR Apache-2.0
//
// Built by build_flow.sh. The stubs Plain and Jumped differ only in the jump.
.assembly extern mscorlib {}
.assembly Proxies {}
.module Proxies.exe

.class public sealed Choose extends [mscorlib]System.MulticastDelegate
{
  .field public static class Choose F0
  .method public specialname rtspecialname instance void .ctor(object o, native int m) runtime managed {}
  .method public virtual instance int32 Invoke(int32 a, int32 b) runtime managed {}

  .method static specialname rtspecialname void .cctor() cil managed
  {
    ldnull
    ldftn int32 [mscorlib]System.Math::Max(int32, int32)
    newobj instance void Choose::.ctor(object, native int)
    stsfld class Choose Choose::F0
    ret
  }
  .method public static int32 Plain(int32 a, int32 b, class Choose d) cil managed
  {
    ldarg.2
    ldarg.0
    ldarg.1
    callvirt instance int32 Choose::Invoke(int32, int32)
    ret
  }
  // The same behind a jump over an instruction that never runs.
  .method public static int32 Jumped(int32 a, int32 b, class Choose d) cil managed
  {
    br.s START
    ldnull
  START:
    ldarg.2
    ldarg.0
    ldarg.1
    callvirt instance int32 Choose::Invoke(int32, int32)
    ret
  }
}

.class public P extends [mscorlib]System.Object
{
  .method public static void Main() cil managed
  {
    .entrypoint
    ldc.i4.2
    ldc.i4.5
    ldsfld class Choose Choose::F0
    call int32 Choose::Plain(int32, int32, class Choose)
    call void [mscorlib]System.Console::WriteLine(int32)
    ldc.i4.3
    ldc.i4.7
    ldsfld class Choose Choose::F0
    call int32 Choose::Jumped(int32, int32, class Choose)
    call void [mscorlib]System.Console::WriteLine(int32)
    ret
  }
}
