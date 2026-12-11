// XRef - a .NET app whose own libraries live in encrypted manifest resources, loaded by an AssemblyResolve handler (#412)
// Copyright (c) 2026 Alexander Panasenko
// Contact: alex@prod.codes
// Author: https://prod.codes/about/
// Project: https://github.com/alex09x/xref
// SPDX-License-Identifier: MIT OR Apache-2.0
//
// The app references three libraries: Ledger and Routing exist only inside its resources, Spare
// nowhere. The module initializer registers a handler on AppDomain.AssemblyResolve that hashes the
// requested simple name (SHA-1 over its UTF-16 bytes), names the resource "asm." plus the hash in
// Base64, reads a method byte, decrypts the rest (XOR through MaskStream, or AES through
// CryptoStream), inflates it and loads the bytes. build_embedded.sh packs the resources.
using System;
using System.IO;
using System.IO.Compression;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Security.Cryptography;
using System.Text;

namespace Xref.Embedded
{
    public static class Program
    {
        public static int Main()
        {
            var book = new Xref.Ledger.Book();
            book.Post(new Xref.Ledger.Entry("rent", 1200));
            book.Post(new Xref.Ledger.Entry("power", 80));
            var graph = new Xref.Routing.Graph(4);
            graph.Connect(0, 1);
            graph.Connect(1, 3);
            int hops = Xref.Routing.Planner.Hops(graph, 0, 3);
            Console.WriteLine($"{book.Total} {hops} {Xref.Spare.Tally.Count()}");
            return 0;
        }
    }

    /// <summary>Loads the app's libraries from its own resources.</summary>
    internal static class Loader
    {
        private const string Prefix = "asm.";
        private static readonly byte[] Key =
            { 0x3a, 0x91, 0x5c, 0x07, 0xe2, 0x48, 0xb6, 0x1d, 0x70, 0xc9, 0x24, 0x8f, 0x53, 0xae, 0x0b, 0x66 };
        private static readonly byte[] Iv =
            { 0x11, 0x72, 0xd4, 0x39, 0x8a, 0xef, 0x05, 0x6c, 0xb3, 0x47, 0x9e, 0x20, 0xc5, 0x7b, 0x14, 0xd8 };
        private static readonly byte[] Mask = { 0x5a, 0x17, 0xc3, 0x88, 0x2e, 0x61, 0xf4 };

        [ModuleInitializer]
        internal static void Register()
        {
            AppDomain.CurrentDomain.AssemblyResolve += Resolve;
        }

        private static Assembly Resolve(object sender, ResolveEventArgs args)
        {
            string name = new AssemblyName(args.Name).Name;
            byte[] hash = SHA1.Create().ComputeHash(Encoding.Unicode.GetBytes(name));
            string resource = Prefix + Convert.ToBase64String(hash);
            Stream raw = typeof(Loader).Assembly.GetManifestResourceStream(resource);
            if (raw == null)
            {
                return null;
            }
            int method = raw.ReadByte();
            Stream plain;
            if (method == 1)
            {
                plain = new MaskStream(raw, Mask);
            }
            else
            {
                Aes aes = Aes.Create();
                aes.Key = Key;
                aes.IV = Iv;
                plain = new CryptoStream(raw, aes.CreateDecryptor(), CryptoStreamMode.Read);
            }
            var inflate = new DeflateStream(plain, CompressionMode.Decompress);
            var output = new MemoryStream();
            inflate.CopyTo(output);
            byte[] bytes = output.ToArray();
            try
            {
                return Assembly.Load(bytes);
            }
            catch (BadImageFormatException)
            {
                string path = Path.Combine(Path.GetTempPath(), name + ".dll");
                File.WriteAllBytes(path, bytes);
                return Assembly.LoadFrom(path);
            }
        }
    }

    /// <summary>Reads another stream, XOR-ing each byte with a repeating mask.</summary>
    internal sealed class MaskStream : Stream
    {
        private readonly Stream inner;
        private readonly byte[] mask;
        private int position;

        public MaskStream(Stream inner, byte[] mask)
        {
            this.inner = inner;
            this.mask = mask;
        }

        public override int Read(byte[] buffer, int offset, int count)
        {
            int read = inner.Read(buffer, offset, count);
            for (int i = 0; i < read; i++)
            {
                buffer[offset + i] ^= mask[(position + i) % mask.Length];
            }
            position += read;
            return read;
        }

        public override bool CanRead => true;
        public override bool CanSeek => false;
        public override bool CanWrite => false;
        public override long Length => throw new NotSupportedException();
        public override long Position
        {
            get => position;
            set => throw new NotSupportedException();
        }
        public override void Flush() { }
        public override long Seek(long offset, SeekOrigin origin) => throw new NotSupportedException();
        public override void SetLength(long value) => throw new NotSupportedException();
        public override void Write(byte[] buffer, int offset, int count) => throw new NotSupportedException();
    }
}
