// XRef - the .NET fixture whose string keys come from a module initializer's virtual machine (#371)
// Copyright (c) 2026 Alexander Panasenko
// Contact: alex@prod.codes
// Author: https://prod.codes/about/
// Project: https://github.com/alex09x/xref
// SPDX-License-Identifier: MIT OR Apache-2.0
//
// Written by hand in the shape some commercial obfuscators emit. A type that build_runtime_vm.sh
// renames to <Module>{GUID} builds, in its static constructor, an object whose integer fields are
// the keys of the strings: it reads its own file through Assembly.Location and hashes it, creates
// the object with Activator.CreateInstance, decrypts the bytecode resource "vm.bin" with AES and
// runs a tiny virtual machine over it, whose store instruction sets the fields by reflection. The
// string decryptor decrypts the table "strings.bin" on its first call and reads length-prefixed
// UTF-16 entries from it. Every call passes `K ^ <Module>{GUID}.Box.X`, which folds only when the
// keys are known. The tests read RuntimeVm.dll and never run it.

using System;
using System.Collections.Generic;
using System.IO;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Security.Cryptography;
using System.Text;

// The key holder. Its name is exactly as long as "<Module>{3F2504E0-4F89-11D3-9A0C-0305E82C3301}",
// so build_runtime_vm.sh overwrites it in the #Strings heap without moving any offset.
internal static class RuntimeVmKeyHolderRenamedToModuleGuidByTheShXy
{
    internal static Xref.RuntimeVm.Holder Box;

    static RuntimeVmKeyHolderRenamedToModuleGuidByTheShXy()
    {
        // The integrity check: the file itself, hashed. Its first byte with bit 8 set, shifted
        // down, is 1 for any file.
        string path = typeof(Xref.RuntimeVm.Holder).Assembly.Location;
        FileStream file = new FileStream(path, FileMode.Open, FileAccess.Read);
        byte[] image = new byte[file.Length];
        file.Read(image, 0, image.Length);
        file.Close();
        SHA1 sha = SHA1.Create();
        byte[] digest = sha.ComputeHash(image);

        Box = (Xref.RuntimeVm.Holder)Activator.CreateInstance(typeof(Xref.RuntimeVm.Holder));
        Xref.RuntimeVm.Vm vm = new Xref.RuntimeVm.Vm();
        vm.Target = Box;
        vm.Salt = (digest[0] | 0x100) >> 8;

        // The bytecode: 1 push int32, 2 xor, 3 fold through a union, 4 store into a named field.
        byte[] code = Xref.RuntimeVm.Crypt.Open("vm.bin");
        List<Xref.RuntimeVm.Op> program = new List<Xref.RuntimeVm.Op>();
        BinaryReader reader = new BinaryReader(new MemoryStream(code));
        while (reader.BaseStream.Position < reader.BaseStream.Length)
        {
            switch (reader.ReadByte())
            {
                case 1:
                    program.Add(new Xref.RuntimeVm.Push { Value = reader.ReadInt32() });
                    break;
                case 2:
                    program.Add(new Xref.RuntimeVm.Xor());
                    break;
                case 3:
                    program.Add(new Xref.RuntimeVm.Half());
                    break;
                case 4:
                    int length = reader.ReadByte();
                    program.Add(new Xref.RuntimeVm.Store { Name = Encoding.ASCII.GetString(reader.ReadBytes(length)) });
                    break;
                default:
                    throw new InvalidDataException();
            }
        }
        foreach (Xref.RuntimeVm.Op op in program)
        {
            op.Run(vm);
        }
    }
}

namespace Xref.RuntimeVm
{
    // The object the keys live in; only the virtual machine's store instruction sets them.
#pragma warning disable CS0649
    internal sealed class Holder
    {
        internal int A;
        internal int B;
        internal int C;
    }
#pragma warning restore CS0649

    // The virtual machine's state: a stack of boxed values and the object it fills.
    internal sealed class Vm
    {
        internal object[] Stack = new object[8];
        internal int Top;
        internal int Salt;
        internal object Target;

        internal void Put(object value) { Stack[Top++] = value; }
        internal object Take() { return Stack[--Top]; }
    }

    internal abstract class Op
    {
        internal abstract void Run(Vm vm);
    }

    internal sealed class Push : Op
    {
        internal int Value;
        internal override void Run(Vm vm) { vm.Put(Value + vm.Salt - 1); }
    }

    internal sealed class Xor : Op
    {
        internal override void Run(Vm vm)
        {
            int right = (int)vm.Take();
            int left = (int)vm.Take();
            vm.Put(left ^ right);
        }
    }

    // A number seen through an explicit-layout union: its low half read signed, its high half
    // unsigned.
    [StructLayout(LayoutKind.Explicit)]
    internal struct Word
    {
        [FieldOffset(0)] internal int Whole;
        [FieldOffset(0)] internal short Low;
        [FieldOffset(2)] internal ushort High;
    }

    internal sealed class Half : Op
    {
        internal override void Run(Vm vm)
        {
            Word word = default;
            word.Whole = (int)vm.Take();
            vm.Put(word.Low ^ word.High);
        }
    }

    // Stores the top of the stack into a field of the target by name; only a boxed int counts.
    internal sealed class Store : Op
    {
        internal string Name;
        internal override void Run(Vm vm)
        {
            object value = vm.Take();
            if (value.GetType() != typeof(int))
            {
                value = 0;
            }
            FieldInfo field = typeof(Holder).GetField(Name, BindingFlags.Instance | BindingFlags.NonPublic | BindingFlags.Public);
            field.SetValue(vm.Target, value);
        }
    }

    // Both resources are AES-128-CBC with PKCS #7 padding under one key.
    internal static class Crypt
    {
        internal static byte[] Open(string name)
        {
            Stream resource = typeof(Crypt).Assembly.GetManifestResourceStream(name);
            byte[] sealedBytes = new byte[resource.Length];
            resource.Read(sealedBytes, 0, sealedBytes.Length);
            Aes aes = Aes.Create();
            aes.Key = new byte[] { 0x52, 0x75, 0x6e, 0x74, 0x69, 0x6d, 0x65, 0x56, 0x6d, 0x2d, 0x6b, 0x65, 0x79, 0x2d, 0x31, 0x36 };
            aes.IV = new byte[] { 0x10, 0x32, 0x54, 0x76, 0x98, 0xba, 0xdc, 0xfe, 0x01, 0x23, 0x45, 0x67, 0x89, 0xab, 0xcd, 0xef };
            MemoryStream plain = new MemoryStream();
            CryptoStream crypto = new CryptoStream(plain, aes.CreateDecryptor(), CryptoStreamMode.Write);
            crypto.Write(sealedBytes, 0, sealedBytes.Length);
            crypto.FlushFinalBlock();
            return plain.ToArray();
        }
    }

    // The string decryptor: the table is decrypted once, then each call reads one entry.
    internal static class Strings
    {
        private static byte[] table;

        internal static string Get(int offset)
        {
            if (table == null)
            {
                table = Crypt.Open("strings.bin");
            }
            int length = BitConverter.ToInt32(table, offset);
            return Encoding.Unicode.GetString(table, offset + 4, length);
        }
    }

    internal static class Program
    {
        private static void Main()
        {
            Open();
            Close();
            Reset();
            Status();
        }

        internal static void Open()
        {
            Console.WriteLine(Strings.Get(0x18FAD465 ^ RuntimeVmKeyHolderRenamedToModuleGuidByTheShXy.Box.A));
        }

        internal static void Close()
        {
            Console.WriteLine(Strings.Get(0x7A85F22D ^ RuntimeVmKeyHolderRenamedToModuleGuidByTheShXy.Box.B));
        }

        // The key C goes through the union and the typed box check.
        internal static void Reset()
        {
            Console.WriteLine(Strings.Get(-31855 ^ RuntimeVmKeyHolderRenamedToModuleGuidByTheShXy.Box.C));
        }

        internal static void Status()
        {
            Console.WriteLine(Strings.Get(0x18FAD405 ^ RuntimeVmKeyHolderRenamedToModuleGuidByTheShXy.Box.A));
        }
    }
}
