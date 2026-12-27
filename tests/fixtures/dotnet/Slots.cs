// xref - methods reached through a slot of a generic type, a base interface or another assembly
// (#509-#513)
// Copyright (c) 2026 Alexander Panasenko
// Contact: alex@prod.codes
// Author: https://prod.codes/about/
// Project: https://github.com/alex09x/xref
// SPDX-License-Identifier: MIT OR Apache-2.0
using System;
using System.Collections.Generic;

// Calls in generic code (#509).
namespace Shelf
{
    abstract class Report<T>
    {
        public void Run(T title) { Print(title); }
        protected abstract void Print(T title);
    }
    class Letter : Report<string>
    {
        protected override void Print(string title) { Console.WriteLine("letter " + title); }
    }
    interface IStore<T> { void Put(T item); }
    class Shelf : IStore<int>
    {
        public void Put(int item) { Console.WriteLine("shelf " + item); }
    }
    class ByLength : IComparer<string>
    {
        public int Compare(string a, string b) { return a.Length - b.Length; }
    }
    class P
    {
        static void Fill<T>(IStore<T> store, T item) { store.Put(item); }
        static bool Sorted<T>(T a, T b, IComparer<T> order) { return order.Compare(a, b) <= 0; }
        // Other instances, which never reach Shelf::Put.
        static void Words(IStore<string> store) { store.Put("word"); }
        static void Lists<T>(IStore<List<T>> store) { store.Put(new List<T>()); }
        static void Main()
        {
            new Letter().Run("one");
            Fill(new Shelf(), 2);
            Console.WriteLine(Sorted("fig", "pear", new ByLength()));
        }
    }
}

// An interface of a base class (#510).
namespace Zoo
{
    interface IAnimal { string Sound(); }
    class Dog : IAnimal { public virtual string Sound() { return "woof"; } }
    class Puppy : Dog { public override string Sound() { return "yip"; } }
    class Pug : Puppy { public override string Sound() { return "snort"; } }
    class P
    {
        static void Hear(IAnimal animal) { Console.WriteLine(animal.Sound()); }
        static void Main() { Hear(new Puppy()); }
    }
}

// Only another derived class has the interface.
namespace Kennel
{
    interface IAnimal { string Sound(); }
    class Dog { public virtual string Sound() { return "woof"; } }
    class Guide : Dog, IAnimal { }
    class Puppy : Dog { public override string Sound() { return "yip"; } }
    class P
    {
        static void Hear(IAnimal animal) { Console.WriteLine(animal.Sound()); }
        static void Main() { Hear(new Guide()); }
    }
}

// A new virtual method hides the base one.
namespace Lab
{
    interface IAnimal { string Sound(); }
    class Dog : IAnimal { public virtual string Sound() { return "woof"; } }
    class Robot : Dog { public new virtual string Sound() { return "beep"; } }
    class Puppy : Robot { public override string Sound() { return "yip"; } }
    class P
    {
        static void Hear(IAnimal animal) { Console.WriteLine(animal.Sound()); }
        static void Bark(Dog dog) { Console.WriteLine(dog.Sound()); }
        static void Main() { Hear(new Puppy()); Bark(new Puppy()); }
    }
}

// Names that callers and calls print (#511).
namespace Names
{
    abstract class Report<T>
    {
        public void Run(T title) { Print(title); }
        protected abstract void Print(T title);
    }
    class Letter : Report<string>
    {
        protected override void Print(string title) { Console.WriteLine("letter " + title); }
    }
    class Pair<T>
    {
        public T First, Second;
        public bool Sorted(IComparer<T> order) { return order.Compare(First, Second) <= 0; }
    }
    class P
    {
        static void Show<T>(T x) { Console.WriteLine(x); }
        static void Main()
        {
            new Letter().Run("one");
            Show(new Pair<int> { First = 1, Second = 2 }.Sorted(Comparer<int>.Default));
        }
    }
}

// A field and a method given by name to refs (#512).
namespace Pantry
{
    class Jar
    {
        int cookies = 5;
        void Eat(int n) { cookies = cookies - n; }
        static void Main()
        {
            var jar = new Jar();
            jar.Eat(2);
            Console.WriteLine(jar.cookies);
        }
    }
}

// Slots of another assembly (#513).
namespace Fruit
{
    class ByLength : IComparer<string>
    {
        public int Compare(string a, string b) { return a.Length - b.Length; }
    }
    // Only mscorlib calls it: no other code here names the interface.
    class Same : IEqualityComparer<string>
    {
        public bool Equals(string a, string b) { return a.Length == b.Length; }
        public int GetHashCode(string a) { return a.Length; }
    }
    class Label
    {
        public override string ToString() { return "label"; }
    }
    struct Weight
    {
        public int Grams;
        public override string ToString() { return Grams + " grams"; }
    }
    class P
    {
        static void Show(object x) { Console.WriteLine(x.ToString()); }
        static void Main()
        {
            var names = new List<string> { "cherry", "fig" };
            names.Sort(new ByLength());
            Show(names[0]);
            Show(new Label());
            Show(new Weight { Grams = 30 });
            Show(new HashSet<string>(new Same()).Add("kiwi"));
        }
    }
}
