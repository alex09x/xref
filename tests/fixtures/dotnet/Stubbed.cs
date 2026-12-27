// xref - calls through proxy stubs that reach an implementation or an override (#508)
// Copyright (c) 2026 Alexander Panasenko
// Contact: alex@prod.codes
// Author: https://prod.codes/about/
// Project: https://github.com/alex09x/xref
// SPDX-License-Identifier: MIT OR Apache-2.0
//
// The map in Binder holds the tokens of ISink::Send and Job::Step: keep the order of the types.
using System;
using System.Collections.Generic;
using System.Reflection;

public interface ISink { void Send(string text); }
public abstract class Job { public abstract void Step(int n); }

public class Net : ISink { public void Send(string text) { Console.WriteLine("net " + text); } }
public class Copy : Job { public override void Step(int n) { Console.WriteLine("copy " + n); } }

public delegate void SendCall(ISink sink, string text);
public delegate void StepCall(Job job, int n);

// Static methods that invoke the delegate they get as the last argument.
public static class Relay
{
    public static SendCall F0;
    public static StepCall F1;
    static Relay() { Binder.Bind(typeof(Relay).TypeHandle); }
    public static void Send(ISink sink, string text, SendCall d) { d(sink, text); }
    public static void Step(Job job, int n, StepCall d) { d(job, n); }
}

// Fills the delegate fields of a type from a map of field token to method token.
public static class Binder
{
    static Dictionary<int, int> map;
    public static void Bind(RuntimeTypeHandle handle)
    {
        map = new Dictionary<int, int> { { 0x04000001, 0x06000001 }, { 0x04000002, 0x06000002 } };
        foreach (var field in Type.GetTypeFromHandle(handle).GetFields())
        {
            var method = (MethodInfo)typeof(Binder).Module.ResolveMethod(map[field.MetadataToken]);
            field.SetValue(null, Delegate.CreateDelegate(field.FieldType, method));
        }
    }
}

public class P
{
    public static void Run(ISink sink, Job job)
    {
        sink.Send("one");
        Relay.Send(sink, "two", Relay.F0);
        Relay.Step(job, 3, Relay.F1);
    }
    static void Main() { Run(new Net(), new Copy()); }
}

// A direct call of a base method runs that method and no override.
public class Plain { public virtual void Step(int n) { Console.WriteLine("plain " + n); } }
public class Twice : Plain { public override void Step(int n) { base.Step(n); base.Step(n); } }
