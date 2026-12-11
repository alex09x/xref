// XRef - a .NET library whose method bodies a JIT compileMethod hook swaps in from unmanaged memory (#413)
// Copyright (c) 2026 Alexander Panasenko
// Contact: alex@prod.codes
// Author: https://prod.codes/about/
// Project: https://github.com/alex09x/xref
// SPDX-License-Identifier: MIT OR Apache-2.0
//
// build_jit_bodies.sh copies the IL code of the Ledger methods and of Invoice.Summary into the
// resource "code.bin" (a count, then the RVA of each stub's IL code, the size and the real code),
// encrypts it with AES-CBC under the key Loader.Key derives and replaces each method's code in the
// file with a stub, keeping its header. Ledger.Spare is stubbed too but left out of the table. The
// module initializer decrypts the resource, copies each body into memory from a VirtualAlloc
// delegate, records it in Loader.Table under the address of the stub's IL code, and writes the
// pointer of a compileMethod hook over the JIT's vtable slot; the hook gives the JIT the real code.

using System;
using System.Collections;
using System.Diagnostics;
using System.IO;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Security.Cryptography;

namespace Xref.JitBodies
{
    public static class Ledger
    {
        public static int Balance(int days)
        {
            int total = 0;
            for (int day = 0; day < days; day++)
            {
                total += (day * 48271) ^ 0x1D3F;
            }
            return total - 0x2B67;
        }

        public static string Account(string owner)
        {
            return string.Concat("acct-", owner, "-north");
        }

        public static long Digest(byte[] data)
        {
            long hash = 0x6C8E9CF5L;
            foreach (byte value in data)
            {
                hash = hash * 131 + value;
            }
            return hash;
        }

        public static bool IsLarge(int amount)
        {
            return amount > 77777;
        }

        public static int Spread(int low, int high)
        {
            return Math.Abs(high - low) * 4093;
        }

        public static int Spare(int value)
        {
            return value * 6007 + 3;
        }
    }

    public sealed class Invoice
    {
        public int Amount;

        public string Summary()
        {
            return "invoice of " + Amount.ToString() + " units";
        }
    }

    // What the table keeps for one method: the stub's IL address it is keyed by, where its real IL
    // is and how long it is.
    internal sealed class Entry
    {
        internal IntPtr Stub;
        internal IntPtr Code;
        internal int Size;
    }

    [StructLayout(LayoutKind.Sequential)]
    internal struct MethodInfo
    {
        public IntPtr Method;
        public IntPtr Scope;
        public IntPtr ILCode;
        public uint ILCodeSize;
        public uint MaxStack;
    }

    internal static class Loader
    {
        internal static Hashtable Table;
        private static CompileMethod original;
        private static CompileMethod hook;

        [UnmanagedFunctionPointer(CallingConvention.Winapi)]
        private delegate IntPtr Allocate(IntPtr lpAddress, uint dwSize, uint flAllocationType, uint flProtect);

        [UnmanagedFunctionPointer(CallingConvention.StdCall)]
        private delegate uint CompileMethod(IntPtr classthis, IntPtr comp, ref MethodInfo info, uint flags, IntPtr nativeEntry, ref uint nativeSizeOfCode);

        [DllImport("kernel32.dll", CharSet = CharSet.Ansi)]
        private static extern IntPtr LoadLibrary(string name);

        [DllImport("kernel32.dll", CharSet = CharSet.Ansi)]
        private static extern IntPtr GetProcAddress(IntPtr module, string name);

        [DllImport("kernel32.dll")]
        private static extern bool VirtualProtect(IntPtr address, UIntPtr size, uint protect, out uint old);

        [DllImport("clrjit.dll", CallingConvention = CallingConvention.StdCall)]
        private static extern IntPtr getJit();

        [ModuleInitializer]
        internal static void Start()
        {
            if (Debugger.IsAttached)
            {
                return;
            }
            byte[] plain = Decrypt();
            IntPtr image = Marshal.GetHINSTANCE(typeof(Loader).Module);
            IntPtr kernel = LoadLibrary("kernel32.dll");
            Allocate allocate = (Allocate)Marshal.GetDelegateForFunctionPointer(GetProcAddress(kernel, "VirtualAlloc"), typeof(Allocate));
            BinaryReader reader = new BinaryReader(new MemoryStream(plain));
            int count = reader.ReadInt32();
            Table = new Hashtable();
            for (int index = 0; index < count; index++)
            {
                int rva = reader.ReadInt32();
                int size = reader.ReadInt32();
                byte[] code = reader.ReadBytes(size);
                IntPtr memory = allocate(IntPtr.Zero, (uint)size, 0x3000, 0x40);
                Marshal.Copy(code, 0, memory, size);
                Entry entry = new Entry();
                entry.Stub = IntPtr.Add(image, rva);
                entry.Code = memory;
                entry.Size = size;
                // `ToInt64` called on the field's address (`ldflda`).
                Table[entry.Stub.ToInt64()] = entry;
            }
            Install();
        }

        private static byte[] Key()
        {
            byte[] key = new byte[16];
            for (int at = 0; at < key.Length; at++)
            {
                key[at] = (byte)((at * 73 + 41) ^ 0x5C);
            }
            return key;
        }

        private static byte[] Decrypt()
        {
            Stream stream = typeof(Loader).Assembly.GetManifestResourceStream("code.bin");
            BinaryReader reader = new BinaryReader(stream);
            int length = reader.ReadInt32();
            byte[] iv = reader.ReadBytes(16);
            byte[] sealedCode = reader.ReadBytes(length);
            Aes aes = Aes.Create();
            aes.Key = Key();
            aes.IV = iv;
            ICryptoTransform transform = aes.CreateDecryptor();
            MemoryStream output = new MemoryStream();
            CryptoStream crypto = new CryptoStream(output, transform, CryptoStreamMode.Write);
            crypto.Write(sealedCode, 0, sealedCode.Length);
            crypto.FlushFinalBlock();
            return output.ToArray();
        }

        private static void Install()
        {
            IntPtr jit = getJit();
            IntPtr vtable = Marshal.ReadIntPtr(jit);
            IntPtr slot = Marshal.ReadIntPtr(vtable);
            original = (CompileMethod)Marshal.GetDelegateForFunctionPointer(slot, typeof(CompileMethod));
            hook = new CompileMethod(Hook);
            IntPtr pointer = Marshal.GetFunctionPointerForDelegate(hook);
            uint old;
            VirtualProtect(vtable, (UIntPtr)8, 0x40, out old);
            Marshal.WriteIntPtr(vtable, pointer);
            VirtualProtect(vtable, (UIntPtr)8, old, out old);
        }

        private static uint Hook(IntPtr classthis, IntPtr comp, ref MethodInfo info, uint flags, IntPtr nativeEntry, ref uint nativeSizeOfCode)
        {
            Entry entry = (Entry)Table[info.ILCode.ToInt64()];
            if (entry != null)
            {
                info.ILCode = entry.Code;
                info.ILCodeSize = (uint)entry.Size;
            }
            return original(classthis, comp, ref info, flags, nativeEntry, ref nativeSizeOfCode);
        }
    }
}
