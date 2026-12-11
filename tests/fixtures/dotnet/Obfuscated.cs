// XRef - the obfuscated .NET fixture: proxy delegates, a string decryptor and mutated constants (#371)
// Copyright (c) 2026 Alexander Panasenko
// Contact: alex@prod.codes
// Author: https://prod.codes/about/
// Project: https://github.com/alex09x/xref
// SPDX-License-Identifier: MIT OR Apache-2.0
//
// Written by hand the way an obfuscator emits code: calls go through delegate fields and stubs,
// strings are XOR-ed bytes a decryptor turns back into text, and constants are arithmetic over
// fields a static constructor sets. The tests read Obfuscated.dll and never run it. The classes
// of #371 are public, so their names stay; Vault holds the members xref gives generated names
// (#387). Three string keys read static fields of a <Module>{GUID} type's nested types, three more
// the fields of the object its static constructor keeps in Instance (#414).

using System;
using System.Text;
using System.Threading;

namespace Xref.Obfuscated
{
    // Private members an obfuscator renamed to dictionary words: xref names them from their roles
    // (#387). Total, the property getters and the overrides keep their names.
    public class Vault
    {
        private int GatherPaleHarbor;
        private int ShallowMarbleHarbor;
        private EventHandler BrightCanyonSignal;

        public int Price { get { return GatherPaleHarbor; } }

        public int Weight { get { return ShallowMarbleHarbor * 3 + 1; } }

        private void SteerHollowCompass(int value) { GatherPaleHarbor = value; }

        private void WatchQuietLantern(EventHandler value)
        {
            EventHandler current = BrightCanyonSignal;
            EventHandler seen;
            do
            {
                seen = current;
                EventHandler next = (EventHandler)Delegate.Combine(seen, value);
                current = Interlocked.CompareExchange(ref BrightCanyonSignal, next, seen);
            }
            while (current != seen);
        }

        private void DropQuietLantern(EventHandler value)
        {
            EventHandler current = BrightCanyonSignal;
            EventHandler seen;
            do
            {
                seen = current;
                EventHandler next = (EventHandler)Delegate.Remove(seen, value);
                current = Interlocked.CompareExchange(ref BrightCanyonSignal, next, seen);
            }
            while (current != seen);
        }

        private int MeasureSilverOrchard(int count) { return count * 7 + ShallowMarbleHarbor; }

        internal static int FoldAmberRiver(int seed) { return seed ^ 0x55; }

        public int Total(int count)
        {
            SteerHollowCompass(count);
            WatchQuietLantern(null);
            DropQuietLantern(null);
            ShallowMarbleHarbor = FoldAmberRiver(count);
            return MeasureSilverOrchard(count) + Price + Weight + new Ledger().CountFrostedBell();
        }

        public override int GetHashCode() { return Price; }

        public override bool Equals(object other) { return other == this; }

        // Its public members are hidden as the type is: the override keeps its name, the rest do not.
        private sealed class Ledger
        {
            public int CountFrostedBell() { return 3; }

            public override int GetHashCode() { return 7; }
        }
    }

    public static class Calc
    {
        public static int Add(int a, int b) { return a + b; }
        public static int Measure(string text) { return text.Length * 3; }
        public static void Print(string text) { Console.WriteLine(text); }
        public static int Mix(int a, int b) { return (a ^ b) + 1; }
    }

    // The proxy delegates, assigned in the static constructor from the methods they stand for.
    public static class Delegates
    {
        public static Func<int, int, int> Add = new Func<int, int, int>(Calc.Add);
        public static Func<string, int> Measure = new Func<string, int>(Calc.Measure);
        public static Action<string> Print = new Action<string>(Calc.Print);
    }

    // The stubs the code calls instead of the real methods.
    public static class Stubs
    {
        public static int P0(int a, int b) { return Delegates.Add(a, b); }
        public static int P1(string text) { return Delegates.Measure(text); }
        public static void P2(string text) { Delegates.Print(text); }
        public static int P3(int a, int b) { return Calc.Mix(a, b); }
    }

    // The fields the mutated constants read, set once in the static constructor.
    public static class K
    {
        public static int A;
        public static int B;
        public static int C;
        public static int D;
        public static long L;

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
    public static class Strings
    {
        static readonly byte[] Data = {
            0x3F, 0x32, 0x30, 0x31, 0x05, 0x02, 0x16, 0x43, 0x02, 0x04, 0x0F, 0x0B, 0x0D, 0x0D, 0x2E, 0x38,
            0x2A, 0x2D, 0x19, 0x41, 0x0E, 0x02, 0x10, 0x00, 0x14, 0x2F, 0x38, 0x2A, 0x2B, 0x09, 0x0F, 0x05,
            0x10, 0x4A, 0x0F, 0x15, 0x08, 0x06, 0x3F, 0x3C, 0x3D, 0x37, 0x05, 0x41, 0x0F, 0x0A, 0x17, 0x16,
            0x2D, 0x28, 0x3B, 0x2A, 0x05, 0x41, 0x07, 0x0E, 0x14, 0x11, 0x1F, 0x38, 0x34, 0x2D, 0x34, 0x40,
            0x07, 0x17, 0x0F, 0x08, 0x28, 0x32, 0x35, 0x3A, 0x0E, 0x41, 0x07, 0x1B, 0x14, 0x0C, 0x14, 0x02,
            0x0C, 0x2E, 0x32, 0x2B, 0x2B, 0x05, 0x41, 0x01, 0x0F, 0x0B, 0x16, 0x03, 0x03, 0x3E, 0x3C, 0x2A,
            0x3C, 0x08, 0x41, 0x10, 0x06, 0x05, 0x01, 0x1F,
        };

        public static string S(int key)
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

        public static string U(int key)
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

    // Renamed in place to <Module>{GUID} by build_obfuscated.sh, as obfuscators name the types
    // they add. Its nested types hold the fields string keys read, set by their static
    // constructors (#414).
    internal static class KeyHolderTypeRenamedToModuleGuidInObfuscated01
    {
        internal static class Fixed
        {
            internal static int Plain;
            internal static int Mixed;
            internal static int Spare;

            static Fixed()
            {
                Plain = 0x2A51;
                // A local the symbolic walk does not follow: only the evaluator computes Mixed.
                int seed = 0x1234;
                Mixed = seed ^ 0x5678;
                Spare = seed;
            }
        }

        // The object the static constructor makes and keeps in Instance (#414): Base is set by
        // its constructor, Flag by the static constructor through the instance, Sum is computed.
        internal sealed class Holder
        {
            internal int Base;
            internal int Flag;
            internal int Sum;
            internal bool Armed;

            internal Holder()
            {
                Base = 0x51C3;
                Armed = true;
            }
        }

        internal static Holder Instance;

        static KeyHolderTypeRenamedToModuleGuidInObfuscated01()
        {
            Instance = new Holder();
            Instance.Flag = 0x1C2D;
            Instance.Sum = Instance.Armed ? Instance.Base * 3 + Instance.Flag : 0;
        }

        internal static class Drifting
        {
            internal static int Seed;

            // A call the evaluator does not model: Seed stays unknown and its key does not fold.
            static Drifting()
            {
                Seed = Environment.TickCount & 0x0F0F;
            }
        }
    }

    public static class Program
    {
        static int Counter;

        public static int Mask()
        {
            return ((K.A - K.B) ^ 0x2C) + (~K.C << 2) - (int)(byte)K.D;
        }

        public static long Wide()
        {
            return K.L ^ 0x30L;
        }

        public static int Unfolded()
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
            Calc.Print(Strings.S(0xC5B ^ KeyHolderTypeRenamedToModuleGuidInObfuscated01.Fixed.Plain));
            Calc.Print(Strings.S(0x7447 ^ KeyHolderTypeRenamedToModuleGuidInObfuscated01.Fixed.Mixed));
            Calc.Print(Strings.S(0x3406 ^ KeyHolderTypeRenamedToModuleGuidInObfuscated01.Drifting.Seed));
            Calc.Print(Strings.S(0x15CE ^ KeyHolderTypeRenamedToModuleGuidInObfuscated01.Instance.Base));
            Calc.Print(Strings.S(0x4D21 ^ KeyHolderTypeRenamedToModuleGuidInObfuscated01.Instance.Flag));
            Calc.Print(Strings.S(0x14C7D ^ KeyHolderTypeRenamedToModuleGuidInObfuscated01.Instance.Sum));
            Console.WriteLine(Stubs.P3(sum, size) + Mask() + Wide() + Unfolded());
        }
    }
}
