// xref - the .NET fixture Hooked.dll: a table of method bodies as a hook of the JIT keeps it (#461)
// Copyright (c) 2026 Alexander Panasenko
//
// Contact: alex@prod.codes
// Author: https://prod.codes/about/
// Project: https://github.com/alex09x/xref
// SPDX-License-Identifier: MIT OR Apache-2.0
//
// The placeholders are at the RVAs that the csc of Mono 6.12 gives them; it hooks nothing.

using System;
using System.Collections;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;

public static class Rules
{
    public static int Limit(int n) { return 0; }        // placeholder of: return n * 3;
    public static bool Allowed(int n) { return true; }  // placeholder of: return Limit(n) < 40;
}
class Entry { internal IntPtr Code; internal int Size; }
static class Loader
{
    static Hashtable table = new Hashtable();

    // Keep the real IL under the address of the placeholder's IL.
    static void Put(int rva, byte[] il)
    {
        Entry entry = new Entry();
        entry.Code = Marshal.AllocHGlobal(il.Length);
        entry.Size = il.Length;
        Marshal.Copy(il, 0, entry.Code, il.Length);
        table[IntPtr.Add(Marshal.GetHINSTANCE(typeof(Loader).Module), rva).ToInt64()] = entry;
    }
    [ModuleInitializer]
    internal static void Start()
    {
        // ldarg.0; ldc.i4.3; mul; ret
        Put(0x2058, new byte[] { 0x02, 0x19, 0x5a, 0x2a });
        // ldarg.0; call Rules::Limit; ldc.i4.s 40; clt; ret
        Put(0x205b, new byte[] { 0x02, 0x28, 0x02, 0x00, 0x00, 0x06, 0x1f, 0x28, 0xfe, 0x04, 0x2a });
    }
    static void Main() { Console.WriteLine(table.Count); }
}
namespace System.Runtime.CompilerServices { class ModuleInitializerAttribute : Attribute { } }
