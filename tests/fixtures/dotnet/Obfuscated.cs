// XRef - the obfuscated .NET fixture: proxy delegates, a string decryptor and mutated constants (#371)
// Copyright (c) 2026 Alexander Panasenko
// Contact: alex@prod.codes
// Author: https://prod.codes/about/
// Project: https://github.com/alex09x/xref
// SPDX-License-Identifier: MIT OR Apache-2.0
//
// Written by hand the way an obfuscator emits code: calls go through delegate fields and stubs,
// strings are XOR-ed bytes a decryptor turns back into text, and constants are arithmetic over
// fields a static constructor sets. The tests read Obfuscated.dll and never run it.

using System;
using System.Text;

namespace Xref.Obfuscated
{
    internal static class Calc
    {
        internal static int Add(int a, int b) { return a + b; }
        internal static int Measure(string text) { return text.Length * 3; }
        internal static void Print(string text) { Console.WriteLine(text); }
        internal static int Mix(int a, int b) { return (a ^ b) + 1; }
    }

    // The proxy delegates, assigned in the static constructor from the methods they stand for.
    internal static class Delegates
    {
        internal static Func<int, int, int> Add = new Func<int, int, int>(Calc.Add);
        internal static Func<string, int> Measure = new Func<string, int>(Calc.Measure);
        internal static Action<string> Print = new Action<string>(Calc.Print);
    }

    // The stubs the code calls instead of the real methods.
    internal static class Stubs
    {
        internal static int P0(int a, int b) { return Delegates.Add(a, b); }
        internal static int P1(string text) { return Delegates.Measure(text); }
        internal static void P2(string text) { Delegates.Print(text); }
        internal static int P3(int a, int b) { return Calc.Mix(a, b); }
    }

    // The fields the mutated constants read, set once in the static constructor.
    internal static class K
    {
        internal static int A;
        internal static int B;
        internal static int C;
        internal static int D;
        internal static long L;

        static K()
        {
            A = 0x5A3;
            B = 0x1F0;
            C = 5;
            D = 0x1FF;
            L = 0x100000000L;
        }
    }

    // The string decryptor: each key holds an offset (above the low byte) and a length.
    internal static class Strings
    {
        static readonly byte[] Data = {
            0x3F, 0x32, 0x30, 0x31, 0x05, 0x02, 0x16, 0x43, 0x02, 0x04, 0x0F, 0x0B, 0x0D, 0x0D, 0x2E, 0x38,
            0x2A, 0x2D, 0x19, 0x41, 0x0E, 0x02, 0x10, 0x00, 0x14, 0x2F, 0x38, 0x2A, 0x2B, 0x09, 0x0F, 0x05,
            0x10, 0x4A, 0x0F, 0x15, 0x08, 0x06,
        };

        internal static string S(int key)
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

        internal static string U(int key)
        {
            int offset = key >> 8;
            int length = key & 0xFF;
            byte[] bytes = new byte[length];
            for (int i = 0; i < length; i++)
            {
                bytes[i] = (byte)(Data[offset + i] ^ (0x5C + i));
            }
            return Encoding.UTF8.GetString(bytes);
        }
    }

    internal static class Program
    {
        static int Counter;

        static int Mask()
        {
            return ((K.A - K.B) ^ 0x2C) + (~K.C << 2) - (int)(byte)K.D;
        }

        static long Wide()
        {
            return K.L ^ 0x30L;
        }

        static int Unfolded()
        {
            return Counter ^ 0x2C;
        }

        static void Main(string[] args)
        {
            Counter = args.Length;
            int sum = Stubs.P0(2, 3);
            int size = Stubs.P1(Strings.S(14));
            Stubs.P2(Strings.S(3595));
            Stubs.P2(Strings.U(6413));
            Console.WriteLine(Stubs.P3(sum, size) + Mask() + Wide() + Unfolded());
        }
    }
}
