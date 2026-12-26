// xref - the .NET fixture Generated.dll: generated names of members of a generic type (#464)
// Copyright (c) 2026 Alexander Panasenko
//
// Contact: alex@prod.codes
// Author: https://prod.codes/about/
// Project: https://github.com/alex09x/xref
// SPDX-License-Identifier: MIT OR Apache-2.0
//
// Three stubs over delegate fields make it look obfuscated. build_flow.sh builds it with the csc of
// Mono 6.12.

using System;

static class Calc
{
    internal static int Add(int a, int b) { return a + b; }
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
class Box<T>
{
    T amberGate;
    internal Box(T x) { amberGate = x; }
    public T Value { get { return amberGate; } }
    internal void PaleHarbor(int n) { HollowCompass(n + 1); }
    internal void HollowCompass(int n) { Console.WriteLine(Value + " " + n); }
}
class Crate
{
    int coldRiver;
    internal Crate(int x) { coldRiver = x; }
    public int Value { get { return coldRiver; } }
    internal void QuietLantern(int n) { Console.WriteLine(Value + " " + n); }
}
class Program
{
    static void Main()
    {
        new Box<int>(Stubs.P0(1, 2)).PaleHarbor(Stubs.P1(5, 2));
        new Crate(7).QuietLantern(Stubs.P2(2, 2));
    }
}