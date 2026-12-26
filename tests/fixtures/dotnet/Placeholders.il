// xref - the .NET fixture Placeholders.dll: placeholder bodies and no table of the real ones (#461)
// Copyright (c) 2026 Alexander Panasenko
//
// Contact: alex@prod.codes
// Author: https://prod.codes/about/
// Project: https://github.com/alex09x/xref
// SPDX-License-Identifier: MIT OR Apache-2.0

.assembly extern mscorlib {}
.assembly Placeholders {}
.module Placeholders.dll
.class public Rules extends [mscorlib]System.Object
{
  .method public static void Reset() cil managed { nop nop ret }
  .method public static string Name(int32 n) cil managed { nop nop ldnull ret }
  .method public static bool Known(int32 n) cil managed { nop nop ldc.i4.0 ret }
  .method public static bool Allowed(int32 n) cil managed { nop nop ldc.i4.1 ret }
}
