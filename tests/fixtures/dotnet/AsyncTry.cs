// xref - test fixture: async methods whose awaits are in a try (#503, #504, #517)
// Copyright (c) 2026 Alexander Panasenko
// Contact: alex@prod.codes
// Author: https://prod.codes/about/
// Project: https://github.com/alex09x/xref
// SPDX-License-Identifier: MIT OR Apache-2.0
using System;
using System.Collections.Generic;
using System.Threading.Tasks;
namespace Xref.AsyncTry {
public class Loop {
    Queue<string> box = new Queue<string>();
    void Print(string s) { Console.WriteLine(s); }
    async Task<string> Next() { await Task.Yield(); return box.Dequeue(); }
    public async Task Read() {
        while (box.Count > 0) {
            try { Print(await Next()); }
            catch (FormatException) { Print("skipped"); }
        }
        Print("closed");
    }
    public async Task Late() {
        Print("open");
        while (box.Count > 0) {
            try { Print(await Next()); }
            catch (FormatException) { Print("skipped"); }
        }
        Print("closed");
    }
}
public class Again {
    Queue<string> box = new Queue<string>(new[] { "a", "b", "c" });
    void Print(string s) { Console.WriteLine(s); }
    async Task<string> Next() { await Task.Yield(); return box.Dequeue(); }
    public async Task Read() {
        try {
            do { Print(await Next()); } while (box.Count > 0);
        }
        finally { Print("closed"); }
    }
}
public class Pair {
    Queue<string> box = new Queue<string>(new[] { "a", "b", "c", "d", "e" });
    void Print(string s) { Console.WriteLine(s); }
    async Task<string> Next() { await Task.Yield(); return box.Dequeue(); }
    public async Task Two() {
        try { Print(await Next()); Print(await Next()); }
        finally { Print("closed"); }
    }
    public async Task OneAndTwo() {
        Print(await Next());
        try { Print(await Next()); Print(await Next()); }
        finally { Print("closed"); }
    }
    public static void Main() {
        var m = new Pair();
        m.Two().Wait();
        m.OneAndTwo().Wait();
    }
}
}
