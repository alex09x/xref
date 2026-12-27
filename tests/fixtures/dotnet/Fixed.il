// xref - the .NET fixture Fixed.dll: tests on fields an obfuscator fixed (#518)
// Copyright (c) 2026 Alexander Panasenko
//
// Contact: alex@prod.codes
// Author: https://prod.codes/about/
// Project: https://github.com/alex09x/xref
// SPDX-License-Identifier: MIT OR Apache-2.0
//
// The GUID-named field of <Module> marks the assembly as obfuscated. Key.Full and Key.Empty are
// set on every way through their static constructor; Key.Some only on one.

.assembly extern mscorlib {}
.assembly Fixed {}
.module Fixed.dll
.field static int32 'a1b2c3d4e5f60718293a4b5c6d7e8f90'

.class public abstract sealed Key extends [mscorlib]System.Object
{
  .field static assembly int32 Full
  .field static assembly int32 Empty
  .field static assembly int32 Some
  .method private static specialname rtspecialname void .cctor() cil managed
  {
    .maxstack 1
        ldc.i4 4711
        stsfld int32 Key::Full
        ldc.i4.0
        stsfld int32 Key::Empty
        ldstr "FIXED"
        call string [mscorlib]System.Environment::GetEnvironmentVariable(string)
        brfalse.s E
        ldc.i4.5
        stsfld int32 Key::Some
    E:  ret
  }
}

.class public Fixed extends [mscorlib]System.Object
{
  .method static void Print(string s) cil managed
  {
        ldarg.0
        call void [mscorlib]System.Console::WriteLine(string)
        ret
  }

  .method static void Run() cil managed
  {
    .maxstack 2
        ldstr "A"
        call void Fixed::Print(string)
        ldsfld int32 Key::Full
        brtrue.s B
        ldstr "never one"
        call void Fixed::Print(string)
    B:  ldsfld int32 Key::Full
        ldsfld int32 Key::Empty
        beq.s C
        ldstr "B"
        call void Fixed::Print(string)
    C:  ldsfld int32 Key::Empty
        brfalse.s D
        ldstr "never two"
        call void Fixed::Print(string)
    D:  ldsfld int32 Key::Some
        brfalse.s F
        ldstr "maybe"
        call void Fixed::Print(string)
    F:  ret
  }
}
