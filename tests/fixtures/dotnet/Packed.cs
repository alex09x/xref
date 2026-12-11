// XRef - a .NET app whose libraries sit in a container assembly packed into one resource (#412)
// Copyright (c) 2026 Alexander Panasenko
// Contact: alex@prod.codes
// Author: https://prod.codes/about/
// Project: https://github.com/alex09x/xref
// SPDX-License-Identifier: MIT OR Apache-2.0
//
// The app references three libraries: Lathe and Prism exist only inside a container assembly,
// Quill nowhere. The container is XOR-ed with a key schedule, Brotli-compressed and embedded as
// one resource, "Xref.Packed.vault". The module initializer registers Loader and makes a Vault, whose constructor
// registers Vault.Serve on AppDomain.ResourceResolve: given a resource name it knows, Serve
// decrypts and decompresses the container and loads it through reflection (GetMethod("Load")
// and Invoke). Loader.Find, the AssemblyResolve handler,
// asks the running assembly for "lib." + Base64(MD5(UTF-16 name + ".x64")), which the CLR then
// finds in the container. build_packed.sh packs it.
using System;
using System.Collections.Generic;
using System.IO;
using System.IO.Compression;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Security.Cryptography;
using System.Text;

namespace Xref.Packed
{
    public static class Program
    {
        public static int Main()
        {
            var spindle = new Xref.Lathe.Spindle();
            spindle.Turn(3);
            Console.WriteLine($"{spindle.Speed} {Xref.Prism.Beam.Split(12)} {Xref.Quill.Ink.Drop()}");
            return 0;
        }
    }

    internal static class Startup
    {
        internal static Vault Vault;

        [ModuleInitializer]
        internal static void Run()
        {
            Vault = new Vault();
            Loader.Register();
        }
    }

    /// <summary>Serves the resources of the container assembly.</summary>
    internal sealed class Vault
    {
        private const string Container = "Xref.Packed.vault";
        private readonly List<string> names;
        private Assembly opened;

        internal Vault()
        {
            names = new List<string>();
            names.AddRange(new[] { "lib.NeAUBqDXhINffbhlwTHxMg==", "lib.wseJF6y6Uw/5esg6AAhYdw==" });
            AppDomain.CurrentDomain.ResourceResolve += new ResolveEventHandler(Serve);
        }

        private Assembly Serve(object sender, ResolveEventArgs args)
        {
            string[] known = names.ToArray();
            bool found = false;
            for (int i = 0; i < known.Length; i++)
            {
                if (known[i] == args.Name)
                {
                    found = true;
                }
            }
            if (!found)
            {
                return null;
            }
            if (opened != null)
            {
                return opened;
            }
            Assembly self = typeof(Vault).Assembly;
            if (self == null)
            {
                return null;
            }
            string chosen = null;
            foreach (string name in self.GetManifestResourceNames())
            {
                if (name == Container)
                {
                    chosen = name;
                }
            }
            if (chosen == null)
            {
                return null;
            }
            Stream stream = self.GetManifestResourceStream(chosen);
            byte[] data = new byte[stream.Length];
            stream.Position = 0;
            stream.Read(data, 0, data.Length);
            stream.Dispose();
            uint state = 0x1B873593;
            for (int i = 0; i < data.Length; i++)
            {
                state = state * 1103515245 + 12345;
                data[i] ^= (byte)(state >> 16);
            }
            var output = new MemoryStream();
            using (var brotli = new BrotliStream(new MemoryStream(data), CompressionMode.Decompress))
            {
                brotli.CopyTo(output);
            }
            // Through reflection, as protectors load their containers.
            MethodInfo load = typeof(Assembly).GetMethod("Load", new[] { typeof(byte[]) });
            opened = (Assembly)load.Invoke(null, new object[] { output.ToArray() });
            return opened;
        }
    }

    /// <summary>Loads the app's libraries from resources by hashed names.</summary>
    internal static class Loader
    {
        internal static void Register()
        {
            AppDomain.CurrentDomain.AssemblyResolve += Find;
        }

        private static Assembly Find(object sender, ResolveEventArgs args)
        {
            string name = new AssemblyName(args.Name).Name;
            // A library setting the evaluator does not model: the run goes on past it.
            RSACryptoServiceProvider.UseMachineKeyStore = true;
            byte[] hash = MD5.Create().ComputeHash(Encoding.Unicode.GetBytes(name + ".x64"));
            string resource = "lib." + Convert.ToBase64String(hash);
            Stream stream = typeof(Loader).Assembly.GetManifestResourceStream(resource);
            if (stream == null)
            {
                return null;
            }
            byte[] data;
            using (var reader = new BinaryReader(stream))
            {
                data = reader.ReadBytes((int)reader.BaseStream.Length);
            }
            return Assembly.Load(data);
        }
    }
}
