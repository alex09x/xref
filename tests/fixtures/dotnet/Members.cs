// xref - the .NET fixture Members.dll: methods called through a slot, shared bodies, nested generic types
// Copyright (c) 2026 Alexander Panasenko
//
// Contact: alex@prod.codes
// Author: https://prod.codes/about/
// Project: https://github.com/alex09x/xref
// SPDX-License-Identifier: MIT OR Apache-2.0
//
// Classes whose methods are called through an interface or a base class (#468), methods that share one
// body (#465), the enumerator of a `List<T>` (#475). build_flow.sh builds it with the csc of Mono 6.12,
// without -deterministic, which is when it stores equal bodies once.

using System;
using System.Collections.Generic;

namespace Xref.Members
{
    interface ISink { void Send(string s); }
    interface IStore<T> { void Put(T x); }
    abstract class Job { public abstract void Step(int n); }

    class Net : ISink { public void Send(string s) { Console.WriteLine("net " + s); } }
    class Log : ISink { void ISink.Send(string s) { Console.WriteLine("log " + s); } }
    class Mem : IStore<int> { public void Put(int x) { Console.WriteLine("mem " + x); } }
    class Res : IDisposable { public void Dispose() { Console.WriteLine("res"); } }
    class Copy : Job { public override void Step(int n) { Console.WriteLine("copy " + n); } }

    class Program
    {
        static void Run(ISink a, ISink b, IStore<int> c, IDisposable d, Job e)
        {
            a.Send("x"); b.Send("y"); c.Put(1); d.Dispose(); e.Step(2);
        }
        static void Main() { Run(new Net(), new Log(), new Mem(), new Res(), new Copy()); }
    }

    class Base { public virtual int Size(string s) { return s.Length; } public void Close() { Console.WriteLine("closed"); } }
    class Wide : Base { public override int Size(string s) { return s.Length * 2; } }
    interface ICloser { void Close(); }
    // Close comes from the base class, and only this class says that it implements the interface.
    class Door : Base, ICloser
    {
        public int Width() { return 0; }
        public bool Locked(string key) { return false; }
        static void Shut(ICloser closer, Base b) { closer.Close(); Console.WriteLine(b.Size("x")); }
        static void Each(List<string> names) { foreach (var x in names) Console.WriteLine(x); }
        static int Widest(Door d) { Shut(d, d); Each(null); return d.Width(); }
    }

    // Put comes from a generic base class: `Tray` says that its T is the int of the interface. `Label`
    // has its own.
    class Bin<T> { public void Put(T x) { Console.WriteLine(x); } }
    class Tray : Bin<int>, IStore<int> { }
    class Label : Bin<string>, IStore<string>
    {
        public new void Put(string x) { Console.WriteLine("label " + x); }
        static void Fill(IStore<string> store) { store.Put("x"); }
    }

    // An interface of another assembly with a generic method.
    class Asker : System.Linq.IQueryProvider
    {
        public System.Linq.IQueryable CreateQuery(System.Linq.Expressions.Expression e) { return null; }
        public System.Linq.IQueryable<T> CreateQuery<T>(System.Linq.Expressions.Expression e) { return null; }
        public object Execute(System.Linq.Expressions.Expression e) { return "all"; }
        public T Execute<T>(System.Linq.Expressions.Expression e) { Console.WriteLine("one"); return default(T); }
        static int Ask(System.Linq.IQueryProvider provider) { return provider.Execute<int>(null); }
    }

    // One body for two methods whose types name their parameters differently.
    class Cup<A> { public A Pour(A what) { return what; } }
    class Jug<B> { public B Fill(B with) { return with; } }
}
