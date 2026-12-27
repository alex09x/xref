// xref - a delegate field bound by token (#515) and fields that getters only look into (#507)
// Copyright (c) 2026 Alexander Panasenko
// Contact: alex@prod.codes
// Author: https://prod.codes/about/
// Project: https://github.com/alex09x/xref
// SPDX-License-Identifier: MIT OR Apache-2.0
//
// Built by build_flow.sh. 0x06000007 is the token of Calc::Add.
using System;
using System.Collections.Generic;
using System.Reflection;

public delegate int Sum(int a, int b);

public static class Relay
{
    public static Sum F0 = (Sum)Delegate.CreateDelegate(typeof(Sum),
        (MethodInfo)typeof(Relay).Module.ResolveMethod(0x06000007));
    public static int Call(int a, int b, Sum d) { return d(a, b); }
}
public static class Calc
{
    public static int Add(int a, int b) { return a + b; }
    internal static int Sub(int a, int b) { return a - b; }
    internal static int Mul(int a, int b) { return a * b; }
}
// Three stubs over delegate fields: with them xref takes the assembly for obfuscated.
static class Stubs
{
    static Func<int, int, int> f0 = Calc.Add, f1 = Calc.Sub, f2 = Calc.Mul;
    internal static int P0(int a, int b) { return f0(a, b); }
    internal static int P1(int a, int b) { return f1(a, b); }
    internal static int P2(int a, int b) { return f2(a, b); }
}
class Shelf<T>
{
    List<T> items = new List<T>();
    string owner;
    public int Count { get { return items.Count; } }
    public bool IsMine { get { return owner == "me"; } }
    internal void Put(T x, string who) { items.Add(x); owner = who; }
}
class Rack
{
    List<int> items = new List<int>();
    string owner;
    public int Count { get { return items.Count; } }
    public bool IsMine { get { return owner == "me"; } }
    internal void Put(int x, string who) { items.Add(x); owner = who; }
}
public class P
{
    public static void Main()
    {
        Console.WriteLine(Relay.Call(2, 3, Relay.F0));
        var shelf = new Shelf<int>();
        shelf.Put(Stubs.P0(1, 2), "me");
        var rack = new Rack();
        rack.Put(Stubs.P1(5, 2) + Stubs.P2(2, 2), "you");
        Console.WriteLine(shelf.Count + " " + shelf.IsMine + " " + rack.Count + " " + rack.IsMine);
    }
}
