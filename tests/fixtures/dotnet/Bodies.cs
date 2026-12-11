// XRef - a .NET library whose method bodies are kept encrypted and written back by its module initializer (#413)
// Copyright (c) 2026 Alexander Panasenko
// Contact: alex@prod.codes
// Author: https://prod.codes/about/
// Project: https://github.com/alex09x/xref
// SPDX-License-Identifier: MIT OR Apache-2.0
//
// build_bodies.sh copies the bodies of the Tariff methods and of Parcel.Describe into the resource
// "bodies.bin" (a count, then an RVA, a size and the body's bytes for each), encrypts it with the
// key schedule of Restorer.Restore and replaces each body in the file with a stub. Tariff.Spare is
// stubbed too but left out of the table, so nothing restores it. The module initializer decrypts
// the resource and writes each body back at GetHINSTANCE plus its RVA through Marshal.Copy.

using System;
using System.IO;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;

namespace Xref.Bodies
{
    public static class Tariff
    {
        public static int Surcharge(int weight)
        {
            int total = 0;
            for (int step = 0; step < weight; step++)
            {
                total += (step * 7) ^ 0x5A17;
            }
            return total + 0x3C4D;
        }

        public static string Label(string city)
        {
            return string.Concat("parcel-to-", city, "-depot");
        }

        public static long Checksum(byte[] data)
        {
            long hash = 0x7F4A7C15L;
            foreach (byte value in data)
            {
                hash = hash * 31 + value;
            }
            return hash;
        }

        public static bool IsHeavy(int weight)
        {
            return weight > 4711;
        }

        public static int Route(int from, int to)
        {
            return Math.Max(from, to) * 1009 - Math.Min(from, to);
        }

        public static int Spare(int value)
        {
            return value * 9001 + 17;
        }
    }

    public sealed class Parcel
    {
        public int Weight;

        public string Describe()
        {
            return "parcel weighing " + Weight.ToString() + " grams";
        }
    }

    internal static class Restorer
    {
        [DllImport("kernel32.dll")]
        private static extern bool VirtualProtect(IntPtr address, UIntPtr size, uint protect, out uint old);

        [ModuleInitializer]
        internal static void Restore()
        {
            Stream stream = typeof(Restorer).Assembly.GetManifestResourceStream("bodies.bin");
            byte[] blob = new byte[(int)stream.Length];
            stream.Read(blob, 0, blob.Length);
            uint key = 0x2545F491;
            for (int at = 0; at < blob.Length; at++)
            {
                key = key * 1103515245 + 12345;
                blob[at] ^= (byte)(key >> 16);
            }
            IntPtr image = Marshal.GetHINSTANCE(typeof(Restorer).Module);
            int count = BitConverter.ToInt32(blob, 0);
            int offset = 4;
            for (int index = 0; index < count; index++)
            {
                int rva = BitConverter.ToInt32(blob, offset);
                int size = BitConverter.ToInt32(blob, offset + 4);
                offset += 8;
                IntPtr target = IntPtr.Add(image, rva);
                uint old;
                VirtualProtect(target, (UIntPtr)size, 0x40, out old);
                Marshal.Copy(blob, offset, target, size);
                VirtualProtect(target, (UIntPtr)size, old, out old);
                offset += size;
            }
        }
    }
}
