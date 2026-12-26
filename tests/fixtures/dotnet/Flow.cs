// xref - the .NET fixture Flow.dll: ways out of try blocks
// Copyright (c) 2026 Alexander Panasenko
//
// Contact: alex@prod.codes
// Author: https://prod.codes/about/
// Project: https://github.com/alex09x/xref
// SPDX-License-Identifier: MIT OR Apache-2.0
//
// `leave` out of a `try`, `lock` or `foreach` to another place than right behind it, an early `return`
// and `break` in one, retry loops around one, and async code in lambdas and local functions (#454,
// #455, #456, #459, #466). build_flow.sh builds it with the csc of Mono 6.12.

using System;
using System.Collections.Generic;
using System.Threading.Tasks;

namespace Xref.Flow
{
    public class Box {
        Queue<int> q = new Queue<int>(new[] { 1, 2 });
        object gate = new object();
        int n;
        void Print(string s) { Console.WriteLine(s); }
        public void Drain(List<string> names) {
            foreach (var x in names) Print(x);
            while (q.Count > 0) Print("left " + q.Dequeue());
            Print("done");
        }
        public void Count() {
            lock (gate) { n = 3; }
            while (n > 0) n--;
            Print("zero");
        }
        public void Pick(List<string> names, List<string> given) {
            var r = new List<string>();
            if (given == null) { foreach (var x in names) r.Add(x); }
            else r = given;
            Print("picked " + r.Count);
        }
        public void PickInTry(List<string> names, List<string> given) {
            var r = new List<string>();
            try {
                if (given == null) {
                    if (names == null) { Print("no names"); return; }
                    foreach (var x in names) r.Add(x);
                }
                else r = given;
                Print("picked " + r.Count);
            } finally { Print("end"); }
        }
    }

    public class Gate {
        object gate = new object();
        Queue<string> q = new Queue<string>(new[] { "1", "500", "2" });
        int last;
        void Print(string s) { Console.WriteLine(s); }
        public bool Put(string s) {
            lock (gate) {
                if (s == null) return false;
                if (q.Count > 9) return false;
                q.Enqueue(s);
            }
            Print("put " + s);
            return true;
        }
        public bool First(List<string> src) {
            foreach (var s in src) {
                try {
                    if (s == null) return false;
                    last = int.Parse(s);
                    return true;
                } catch (FormatException) { Print("skip " + s); }
            }
            return false;
        }
        public void Sum() {
            int sum = 0;
            while (q.Count > 0) {
                try {
                    int n = int.Parse(q.Dequeue());
                    if (n > 100) { Print("too big"); break; }
                    sum += n;
                } catch (FormatException) { break; }
            }
            Print("sum " + sum);
        }
        public Task Later(Task t) {
            return Task.Run(async () => { await t; Print("later"); });
        }
    }

    public class Feed {
        Queue<string> q = new Queue<string>(new[] { "1", "x", "2" });
        int sum;
        void Print(string s) { Console.WriteLine(s); }
        public void Sum() {
            while (q.Count > 0) {
                try {
                    int n = int.Parse(q.Dequeue());
                    if (n < 0) { Print("negative"); break; }
                    if (n > 100) break;
                    sum += n;
                }
                catch (OverflowException) { break; }
                catch (FormatException) { Print("skipped"); }
            }
            Print("sum " + sum);
        }
        async Task Send(string s) { await Task.Yield(); if (s == "x") throw new Exception("bad"); Print("sent " + s); }
        async Task Clean(Exception e) { await Task.Yield(); Print("clean " + e.Message); }
        public Task Thrice(string s) {
            return Task.Run(async () => {
                try { await Send(s); await Send(s); await Send(s); }
                catch (Exception e) { await Clean(e); }
                Print("end");
            });
        }
    }

    class Jumps
    {
        static bool Skip(int i) { return i % 2 == 0; }

        static void Each(int n)
        {
            for (int i = 0; i < n; i++)
            {
                try
                {
                    if (Skip(i)) continue;
                    Console.WriteLine("use " + i);
                }
                catch (Exception e) { Console.WriteLine(e.Message); }
                Console.WriteLine("next");
            }
        }
        static bool Retry(int n)
        {
            while (true)
            {
                try
                {
                    if (n == 0) return false;
                    Console.WriteLine(100 / (n - 3));
                    return true;
                }
                catch (DivideByZeroException) { n--; }
            }
        }
        static void Once(object gate, int n)
        {
            lock (gate)
            {
                if (Skip(n)) return;
                Console.WriteLine("use " + n);
            }
            Console.WriteLine("done");
        }
    }

    public class Late {
        void Print(string s) { Console.WriteLine(s); }
        public async Task Method(Task t) { await t; Print("method"); }
        public Task Lambda(Task t) {
            return Task.Run(async () => { await t; Print("lambda"); });
        }
        public Task Local(Task t) {
            async Task Inner() { await t; Print("local"); }
            return Inner();
        }
    }

    static class Program { static void Main() { } }
}
