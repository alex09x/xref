// XRef - a .NET app shaped like a commercial protector's runtime: encrypted strings and libraries in resources (#412, #414)
// Copyright (c) 2026 Alexander Panasenko
// Contact: alex@prod.codes
// Author: https://prod.codes/about/
// Project: https://github.com/alex09x/xref
// SPDX-License-Identifier: MIT OR Apache-2.0
//
// The app references three libraries: Abacus and Compass exist only inside its resources, Beacon
// nowhere. Strings.Get(key) decrypts a resource into a blob on first use and returns the UTF-16
// string at an offset of it; every key is spelled `K ^ Holder.Shift`, a field the static
// constructor of Holder computes. The resolver's handler caches in a Hashtable under a lock,
// walks the loaded assemblies, names the resource from Get(...) strings plus
// Base64(MD5(UTF-16 upper-case name)) and a platform suffix, and loads the bytes with
// Assembly.Load or through a temporary file and Assembly.LoadFile. build_protector.sh packs the
// resources; the offsets of Strings below are those of its string table.
using System;
using System.Collections;
using System.Collections.Generic;
using System.IO;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Security.Cryptography;
using System.Text;

namespace Xref.Protector
{
    using Holder = KeyHolderTypeRenamedToModuleGuidInProtector001;

    public static class Program
    {
        public static int Main()
        {
            Resolver.Register();
            Console.WriteLine(Strings.Get((0x31A0 ^ 0) ^ Holder.Shift));
            var counter = new Xref.Abacus.Counter();
            counter.Add(3);
            var heading = Xref.Compass.Bearing.Turn(90, 180);
            Console.WriteLine($"{counter.Total} {heading} {Xref.Beacon.Signal.Strength()}");
            return 0;
        }
    }

    // Renamed in place to <Module>{GUID} by build_protector.sh, which makes the assembly read as
    // obfuscated; Shift is computed by its static constructor through a helper (#414).
    internal static class KeyHolderTypeRenamedToModuleGuidInProtector001
    {
        internal static int Shift;

        static KeyHolderTypeRenamedToModuleGuidInProtector001()
        {
            Shift = Mix(0x1F3);
        }

        private static int Mix(int seed)
        {
            int product = seed * 0x2F;
            return (product ^ 0x6A3D) & 0xFFFF;
        }
    }

    /// <summary>Decrypts the app's strings from a resource on first use.</summary>
    internal static class Strings
    {
        private const string Prefix = "Xref.Protector.strings";
        private static byte[] blob;
        private static List<string> cache;
        private static List<int> seen;

        public static string Get(int key)
        {
            if (blob == null)
            {
                Type owner = Type.GetTypeFromHandle(
                    typeof(Strings).Module.ModuleHandle.GetRuntimeTypeHandleFromMetadataToken(0x02000002));
                Assembly self = owner.GetTypeInfo().Assembly;
                Load(typeof(Strings).GetTypeInfo().Assembly.GetManifestResourceStream(Prefix));
                cache = new List<string>();
                seen = new List<int>();
                if (self == null)
                {
                    return null;
                }
            }
            for (int i = 0; i < seen.Count; i++)
            {
                if (seen[i] == key)
                {
                    return cache[i];
                }
            }
            int length = BitConverter.ToInt32(blob, key);
            string text = Encoding.Unicode.GetString(blob, key + 4, length);
            seen.Add(key);
            cache.Add(text);
            return text;
        }

        private static void Load(Stream stream)
        {
            var reader = new BinaryReader(stream);
            int length = (int)reader.BaseStream.Length;
            byte[] data = new byte[length];
            reader.Read(data, 0, length);
            reader.Close();
            byte[] schedule = new byte[32];
            uint state = 0x2545F491;
            for (int i = 0; i < schedule.Length; i++)
            {
                state ^= state << 13;
                state ^= state >> 17;
                state ^= state << 5;
                schedule[i] = (byte)state;
            }
            for (int i = 0; i < data.Length; i++)
            {
                data[i] ^= (byte)(schedule[i % 32] ^ i);
            }
            blob = data;
        }
    }

    /// <summary>Loads the app's libraries from its own resources.</summary>
    internal static class Resolver
    {
        private static readonly Hashtable loaded;
        private static readonly object gate = new object();

        static Resolver()
        {
            loaded = new Hashtable();
            RSACryptoServiceProvider.UseMachineKeyStore = true;
        }

        internal static void Register()
        {
            AppDomain.CurrentDomain.AssemblyResolve += Handle;
        }

        private static Assembly Handle(object sender, ResolveEventArgs args)
        {
            string name = new AssemblyName(args.Name).Name.Trim();
            if (name.Contains(","))
            {
                name = name.Substring(0, name.IndexOf(','));
            }
            lock (gate)
            {
                if (loaded.ContainsKey(name))
                {
                    return (Assembly)loaded[name];
                }
                foreach (Assembly present in AppDomain.CurrentDomain.GetAssemblies())
                {
                    if (present.GetName().Name == name)
                    {
                        return present;
                    }
                }
                Assembly self = typeof(Resolver).GetTypeInfo().Assembly;
                if (self.EntryPoint == null)
                {
                    return null;
                }
                string suffix;
                if (RuntimeInformation.IsOSPlatform(OSPlatform.Windows))
                {
                    suffix = Strings.Get((0x31A0 ^ 72) ^ Holder.Shift);
                }
                else if (RuntimeInformation.IsOSPlatform(OSPlatform.OSX))
                {
                    suffix = Strings.Get((0x31A0 ^ 84) ^ Holder.Shift);
                }
                else if (RuntimeInformation.IsOSPlatform(OSPlatform.Linux))
                {
                    suffix = Strings.Get((0x31A0 ^ 96) ^ Holder.Shift);
                }
                else if (RuntimeInformation.IsOSPlatform(OSPlatform.Create(Strings.Get((0x31A0 ^ 174) ^ Holder.Shift))))
                {
                    suffix = Strings.Get((0x31A0 ^ 112) ^ Holder.Shift);
                }
                else
                {
                    return null;
                }
                suffix += IntPtr.Size == 8
                    ? Strings.Get((0x31A0 ^ 124) ^ Holder.Shift)
                    : Strings.Get((0x31A0 ^ 136) ^ Holder.Shift);
                byte[] hash = new MD5CryptoServiceProvider().ComputeHash(Encoding.Unicode.GetBytes(name.ToUpper()));
                string resource = Strings.Get((0x31A0 ^ 60) ^ Holder.Shift) + Convert.ToBase64String(hash) + suffix;
                Stream stream = self.GetManifestResourceStream(resource);
                if (stream == null)
                {
                    return null;
                }
                byte[] data;
                using (var reader = new BinaryReader(stream))
                {
                    data = reader.ReadBytes((int)reader.BaseStream.Length);
                }
                byte[] key = BitConverter.GetBytes(name.Length * 0x01000193 ^ 0x2C1B3C6D);
                for (int i = 0; i < data.Length; i++)
                {
                    data[i] ^= key[i & 3];
                }
                byte[] body = new byte[data.Length - 1];
                Array.Copy(data, 1, body, 0, body.Length);
                Assembly result = null;
                if (data[0] == 1 && !CryptoConfig.AllowOnlyFipsAlgorithms)
                {
                    result = Assembly.Load(body);
                }
                else
                {
                    string version = self.GetName().Version.ToString();
                    string path = Path.Combine(Path.GetTempPath(), Strings.Get((0x31A0 ^ 148) ^ Holder.Shift), version,
                        name + Strings.Get((0x31A0 ^ 162) ^ Holder.Shift));
                    string folder = Path.GetDirectoryName(path);
                    if (!Directory.Exists(folder))
                    {
                        Directory.CreateDirectory(folder);
                    }
                    if (!File.Exists(path))
                    {
                        var file = new FileStream(path, FileMode.Create);
                        file.Write(body, 0, body.Length);
                        file.Close();
                    }
                    result = Assembly.LoadFile(path);
                }
                loaded[name] = result;
                return result;
            }
        }
    }
}
