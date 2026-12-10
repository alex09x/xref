// XRef - the .NET fixture whose delegate map is built at run time from an encrypted resource (#371)
// Copyright (c) 2026 Alexander Panasenko
// Contact: alex@prod.codes
// Author: https://prod.codes/about/
// Project: https://github.com/alex09x/xref
// SPDX-License-Identifier: MIT OR Apache-2.0
//
// Written by hand in the shape some obfuscators emit: delegate fields that no code assigns
// directly, a loader that decrypts the embedded resource "map.bin" into (field token, method
// token) pairs once, and then creates each delegate with Delegate.CreateDelegate or with a
// DynamicMethod. Stubs take the delegate as their last argument. map.bin holds tokens of this
// assembly, so build_runtime_map.sh compiles twice. The tests read RuntimeMap.dll and never run it.
// Its classes are public, so xref keeps their names instead of generating ones (#387).

using System;
using System.Collections.Generic;
using System.IO;
using System.Reflection;
using System.Reflection.Emit;
using System.Threading;

namespace Xref.RuntimeMap
{
    public delegate int D0(int a, int b);
    public delegate void D1(string text);
    public delegate string D2(int key);
    public delegate void D3(Meter meter, int by);

    // The real methods the stubs reach.
    public static class Work
    {
        public static int Sum(int a, int b) { return a + b; }
        public static int Diff(int a, int b) { return a - b; }
        public static void Show(string text) { Console.WriteLine(text); }
    }

    public sealed class Meter
    {
        public int Total;
        public void Bump(int by) { Total += by; }
    }

    // The delegate fields, filled by the loader for the type that holds them.
    public sealed class H0
    {
        public static D0 F0;
        public static D0 F1;
        static H0() { Loader.Init(typeof(H0).TypeHandle); }
    }

    public sealed class H1
    {
        public static D1 F0;
        public static D2 F1;
        public static D3 F2;
        static H1() { Loader.Init(typeof(H1).TypeHandle); }
    }

    // The stubs: the delegate comes last.
    public static class Stubs
    {
        public static int S0(int a, int b, D0 d) { return d(a, b); }
        public static void S1(string text, D1 d) { d(text); }
        public static string S2(int key, D2 d) { return d(key); }
        public static void S3(Meter meter, int by, D3 d) { d(meter, by); }
    }

    // The keys of the strings, fields of a struct a static constructor sets.
    public struct KeyBox
    {
        public int A;
        public int B;
    }

    public static class Keys
    {
        public static KeyBox Box;

        static Keys()
        {
            Box.A = 0x5A5A;
            Box.B = 0x3C3C;
        }
    }

    // The string decryptor: each key holds an offset (above the low byte) and a length.
    public static class Strings
    {
        static readonly byte[] Data = {
            0x31, 0x3C, 0x2E, 0x7F, 0x0C, 0x0E, 0x03, 0x07, 0x01, 0x01, 0x31, 0x38, 0x2A, 0x3A, 0x12, 0x41,
            0x00, 0x16, 0x09, 0x15, 0x03, 0x03,
        };

        public static string Text(int key)
        {
            int offset = key >> 8;
            int length = key & 0xFF;
            char[] chars = new char[length];
            for (int i = 0; i < length; i++)
            {
                chars[i] = (char)(Data[offset + i] ^ (byte)(0x5C + i));
            }
            return new string(chars);
        }
    }

    // Reads the decrypted pairs.
    public sealed class PairReader
    {
        private readonly BinaryReader reader;

        public PairReader(Stream stream) { reader = new BinaryReader(stream); }
        public int Next() { return reader.ReadInt32(); }
        public void Close() { reader.Close(); }
    }

    public static class Loader
    {
        private static readonly object Gate = new object();
        private static Dictionary<int, int> Map;

        public static void Init(RuntimeTypeHandle handle)
        {
            Monitor.Enter(Gate);
            try
            {
                if (Map == null)
                {
                    Stream stream = typeof(Loader).Assembly.GetManifestResourceStream("map.bin");
                    BinaryReader reader = new BinaryReader(stream);
                    reader.BaseStream.Position = 0;
                    byte[] data = reader.ReadBytes((int)reader.BaseStream.Length);
                    reader.Close();
                    byte[] plain = new byte[data.Length];
                    for (int i = 0; i < data.Length; i++)
                    {
                        int mix = (0x6D2B79F5 >> ((i % 4) << 3)) | (i / 4);
                        plain[i] = (byte)(data[i] ^ mix);
                    }
                    PairReader pairs = new PairReader(new MemoryStream(plain));
                    int count = pairs.Next();
                    Dictionary<int, int> map = new Dictionary<int, int>();
                    for (int i = 0; i < count; i++)
                    {
                        int field = pairs.Next();
                        map.Add(field, pairs.Next());
                    }
                    pairs.Close();
                    Map = map;
                }
            }
            finally
            {
                Monitor.Exit(Gate);
            }
            Type type = Type.GetTypeFromHandle(handle);
            foreach (FieldInfo field in type.GetFields(BindingFlags.Static | BindingFlags.NonPublic | BindingFlags.Public))
            {
                int value;
                if (!Map.TryGetValue(field.MetadataToken, out value))
                {
                    continue;
                }
                bool virtualCall = (value & int.MinValue) != 0;
                MethodBase method = typeof(Loader).Module.ResolveMethod(value & int.MaxValue);
                Delegate made;
                if (!virtualCall)
                {
                    made = Delegate.CreateDelegate(field.FieldType, (MethodInfo)method);
                }
                else
                {
                    ParameterInfo[] parameters = field.FieldType.GetMethod("Invoke").GetParameters();
                    Type[] types = new Type[parameters.Length];
                    for (int i = 0; i < types.Length; i++)
                    {
                        types[i] = parameters[i].ParameterType;
                    }
                    DynamicMethod dynamic = new DynamicMethod("", null, types, typeof(Loader).Module, true);
                    ILGenerator il = dynamic.GetILGenerator();
                    for (int i = 0; i < types.Length; i++)
                    {
                        il.Emit(OpCodes.Ldarg, (short)i);
                    }
                    il.Emit(OpCodes.Callvirt, (MethodInfo)method);
                    il.Emit(OpCodes.Ret);
                    made = dynamic.CreateDelegate(field.FieldType);
                }
                field.SetValue(null, made);
            }
        }
    }

    public static class Program
    {
        public static int Compute(int x)
        {
            int sum = Stubs.S0(x, 3, H0.F0);
            return Stubs.S0(sum, 1, H0.F1);
        }

        public static void Report(Meter meter)
        {
            Stubs.S1(Stubs.S2(0x5A50 ^ Keys.Box.A, H1.F1), H1.F0);
            Stubs.S1(Stubs.S2(0x3630 ^ Keys.Box.B, H1.F1), H1.F0);
            Stubs.S3(meter, 2, H1.F2);
        }

        static void Main(string[] args)
        {
            Meter meter = new Meter();
            Console.WriteLine(Compute(args.Length));
            Report(meter);
        }
    }
}
