// XRef - writes the encrypted delegate map of RuntimeMap.dll from the tokens of a first build (#371)
// Copyright (c) 2026 Alexander Panasenko
// Contact: alex@prod.codes
// Author: https://prod.codes/about/
// Project: https://github.com/alex09x/xref
// SPDX-License-Identifier: MIT OR Apache-2.0
//
// Usage: RuntimeMapTokens RuntimeMap.dll map.bin. Reads the field and method tokens with
// System.Reflection.Metadata, writes a count and (field token, method token) pairs as 32-bit
// little-endian integers, and encrypts them with the loop Loader.Init undoes.

using System;
using System.Collections.Generic;
using System.IO;
using System.Reflection.Metadata;
using System.Reflection.Metadata.Ecma335;
using System.Reflection.PortableExecutable;

internal static class Tokens
{
    // Field (Type.Field) to the method it stands for (Type.Method); a true flag asks for a virtual call.
    private static readonly (string Field, string Method, bool Virtual)[] Entries =
    {
        ("H0.F0", "Work.Sum", false),
        ("H0.F1", "Work.Diff", false),
        ("H1.F0", "Work.Show", false),
        ("H1.F1", "Strings.Text", false),
        ("H1.F2", "Meter.Bump", true),
    };

    private static int Main(string[] args)
    {
        using FileStream file = File.OpenRead(args[0]);
        using PEReader pe = new PEReader(file);
        MetadataReader md = pe.GetMetadataReader();
        Dictionary<string, int> fields = new Dictionary<string, int>();
        Dictionary<string, int> methods = new Dictionary<string, int>();
        foreach (TypeDefinitionHandle typeHandle in md.TypeDefinitions)
        {
            TypeDefinition type = md.GetTypeDefinition(typeHandle);
            string owner = md.GetString(type.Name);
            foreach (FieldDefinitionHandle field in type.GetFields())
            {
                fields[owner + "." + md.GetString(md.GetFieldDefinition(field).Name)] = MetadataTokens.GetToken(field);
            }
            foreach (MethodDefinitionHandle method in type.GetMethods())
            {
                methods[owner + "." + md.GetString(md.GetMethodDefinition(method).Name)] = MetadataTokens.GetToken(method);
            }
        }
        MemoryStream plain = new MemoryStream();
        BinaryWriter writer = new BinaryWriter(plain);
        writer.Write(Entries.Length);
        foreach ((string field, string method, bool virtualCall) in Entries)
        {
            writer.Write(fields[field]);
            writer.Write(virtualCall ? methods[method] | int.MinValue : methods[method]);
        }
        writer.Flush();
        byte[] data = plain.ToArray();
        for (int i = 0; i < data.Length; i++)
        {
            int mix = (0x6D2B79F5 >> ((i % 4) << 3)) | (i / 4);
            data[i] = (byte)(data[i] ^ mix);
        }
        File.WriteAllBytes(args[1], data);
        Console.WriteLine($"{Entries.Length} entries, {data.Length} bytes");
        return 0;
    }
}
