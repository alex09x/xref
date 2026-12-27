// xref - .NET fixture Listing.dll: listings that said something false or took a detour
// (#505, #506, #516, #518, #519)
// Copyright (c) 2026 Alexander Panasenko
// Contact: alex@prod.codes
// Author: https://prod.codes/about/
// Project: https://github.com/alex09x/xref
// SPDX-License-Identifier: MIT OR Apache-2.0
using System;
using System.Collections.Generic;

// A store on one path only is no constant (#506).
static class Settings {
    internal static readonly bool Loud;
    internal static readonly int Places;
    static Settings() {
        if (Environment.GetEnvironmentVariable("SHOP_LOUD") != null) Loud = true;
        try { int.Parse("ten"); Places = 10; }
        catch (FormatException) { }
    }
}
class Shop {
    static void Open() {
        if (Settings.Loud) Console.WriteLine("ding");
        Console.WriteLine("open");
    }
    static int Free(int guests) { return Settings.Places - guests; }
}

// A ?? in front of a member, an index or a comparison keeps its brackets (#505).
class Words {
    static int[] marks;
    static object last;
    static int Count(string text) {
        List<string> found = null;
        foreach (var word in text.Split(' '))
            (found ?? (found = new List<string>())).Add(word);
        return found.Count;
    }
    static int Mark(int i) { return (marks ?? (marks = new int[4]))[i]; }
    static bool IsLast(object o) { return (last ?? (last = new object())) == o; }
    static string Last() { return (string)(last ?? (last = Console.ReadLine())); }
}

// Tests on fields with one value on every way (#518).
static class Key { internal static int Full = 4711, Empty = 0; }
class Flat {
    static void Run() {
        int next = 0;
        while (true) {
            switch (next) {
                case 0: Console.WriteLine("A"); next = 1; if (Key.Full == 0) next = 3; break;
                case 1: Console.WriteLine("B"); next = 3; if (Key.Full != 0) next = 2; break;
                case 2: Console.WriteLine("C"); next = 3; if (Key.Empty == 0) next = 4; break;
                case 3: Console.WriteLine("never"); next = 0; break;
                default: return;
            }
        }
    }
    static bool Same() { return Key.Full == Key.Empty; }
}

// continue and return in a nested try (#516).
class Scale {
    static void Print(string s) { Console.WriteLine(s); }
    static void Weigh(Queue<string> q) {
        while (q.Count > 0) {
            try {
                int n;
                try { n = int.Parse(q.Dequeue()); }
                catch (FormatException) { Print("no number"); continue; }
                Print("weight " + n);
            }
            finally { Print("next"); }
        }
    }
    static void Once(string s) {
        try {
            try {
                if (s == "") return;
                Print("weight " + int.Parse(s));
            }
            catch (FormatException) { Print("no number"); return; }
        }
        finally { Print("next"); }
        Print("done");
    }
}

// A switch without a default (#519).
class Post {
    static void Print(string s) { Console.WriteLine(s); }
    static void Weigh(int kind) {
        switch (kind) {
            case 1: Print("letter"); break;
            case 2: Print("card"); break;
            case 3: Print("parcel"); break;
        }
        Print("next");
    }
    static void Sort(int kind) {
        switch (kind) {
            case 0: Print("letter"); break;
            case 1: Print("card"); break;
            case 3: Print("parcel"); break;
            case 4: Print("crate"); break;
        }
        Print("next");
    }
}
