// XRef - a tiny console app published as a framework-dependent single file, read as a bundle (#411)
// Copyright (c) 2026 Alexander Panasenko
// Contact: alex@prod.codes
// Author: https://prod.codes/about/
// Project: https://github.com/alex09x/xref
// SPDX-License-Identifier: MIT OR Apache-2.0
//
// build_greeter.sh publishes it for osx-arm64 with PublishSingleFile: the apphost Greeter keeps
// Greeter.dll, its deps json and its runtimeconfig json in the bundle, stored as is.
using System;

namespace Xref.Greeter
{
    internal static class Program
    {
        private static string Greeting(string name)
        {
            return "Hello, " + name + "!";
        }

        private static void Main(string[] args)
        {
            Console.WriteLine(Greeting(args.Length > 0 ? args[0] : "world"));
        }
    }
}
