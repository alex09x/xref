// XRef - a clean .NET assembly as the C# compiler emits it, read with and without its portable PDB
// Copyright (c) 2026 Alexander Panasenko
// Contact: alex@prod.codes
// Author: https://prod.codes/about/
// Project: https://github.com/alex09x/xref
// SPDX-License-Identifier: MIT OR Apache-2.0
//
// Nothing here is obfuscated, yet it has what clean code often has and an obfuscator also leaves:
// methods that only pass their arguments to another, several delegate types, and a method taking
// an integer and returning a string, called with constants. build_plain.sh builds Plain.dll with
// Plain.pdb, then PlainMarked.dll, the same file with one internal type renamed to <Module>{GUID}.
using System;
using System.Collections.Generic;

namespace Xref.Plain
{
    public delegate void Changed(int value);
    public delegate int Measure(string text);
    public delegate bool Accept(int value);
    public delegate string Format(int value);
    public delegate void Done();

    public enum Command { Start = 39, Stop = 58, Status = 77 }

    internal static class Quick
    {
        internal static int Calls;

        internal static void Disable()
        {
            Calls++;
            Console.WriteLine("quick edit is off");
        }

        internal static int Double(int x) { return x * 2; }

        internal static int Add(int a, int b) { return a + b; }
    }

    // Takes an integer and returns a string, as a string decryptor does; it is a plain lookup.
    internal static class Labels
    {
        private static readonly string[] Names = { "start", "stop", "status", "restart" };

        internal static string Name(int id) { return Names[id % Names.Length]; }
    }

    internal static class Logger
    {
        internal static bool CanWriteToConsole;
    }

    // Renamed to <Module>{3F2504E0-4F89-11D3-9A0C-0305E82C3301} in PlainMarked.dll only.
    internal static class PlainHolderRenamedToModuleGuidOnlyInMarkedCopy
    {
        internal static int Seed = 7;
    }

    internal sealed class Bot
    {
        private readonly List<Command> commands = new List<Command>();

        internal Bot()
        {
            commands.Add(Command.Start);
            commands.Add(Command.Status);
            Send(Command.Stop);
        }

        internal void Send(Command command)
        {
            commands.Add(command);
            Console.WriteLine("sent a command");
        }

        internal int Count() { return commands.Count; }

        internal IEnumerable<int> Evens(int limit)
        {
            for (int i = 0; i < limit; i++)
            {
                if (i % 2 == 0)
                {
                    yield return i;
                }
            }
        }
    }

    public static class Program
    {
        // Methods that only pass their arguments on: clean code has them too.
        private static void Go() { Quick.Disable(); }

        private static int Twice(int x) { return Quick.Double(x); }

        private static int Sum(int a, int b) { return Quick.Add(a, b); }

        public static void Main(string[] args)
        {
            Console.ForegroundColor = ConsoleColor.Green;
            Logger.CanWriteToConsole = true;
            Go();
            Console.WriteLine("twice and sum: " + (Twice(args.Length) + Sum(1, 2)));
            Console.WriteLine("label: " + Labels.Name(1));
            Bot bot = new Bot();
            foreach (int even in bot.Evens(10))
            {
                Console.WriteLine("even: " + even);
            }
            Console.WriteLine("commands: " + bot.Count() + ", seed: " + PlainHolderRenamedToModuleGuidOnlyInMarkedCopy.Seed);
            Console.ResetColor();
        }
    }
}
