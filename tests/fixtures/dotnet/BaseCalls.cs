// xref - test fixture: calls of the base class version of a method (#502)
// Copyright (c) 2026 Alexander Panasenko
// Contact: alex@prod.codes
// Author: https://prod.codes/about/
// Project: https://github.com/alex09x/xref
// SPDX-License-Identifier: MIT OR Apache-2.0
using System;
namespace Xref.Calls {
class Shop {
    public virtual int Price(string item) { return item.Length * 10; }
    public virtual string Title { get { return "shop"; } }
    public void Open() { Console.WriteLine("open"); }
}
class Sale : Shop {
    public override int Price(string item) {
        if (item == "gift") return 0;
        return base.Price(item);
    }
    public override string Title { get { return "sale in the " + base.Title; } }
    public new void Open() { base.Open(); }
    int Before(string item) { return base.Price(item); }
    int Now(string item) { return this.Price(item); }
    int Any(string item) { return base.Price(item == "" ? "tea" : item); }
    static int Of(Shop @base) { return @base.Price("gift"); }
    void Shut() { Open(); }
    static void Main() {
        var s = new Sale();
        s.Open();
        Console.WriteLine(s.Title + ", tea " + s.Price("tea"));
        Console.WriteLine("gift " + s.Before("gift") + " " + s.Now("gift") + " " + Of(s));
        Console.WriteLine(new Tag());
    }
}
struct Tag {
    public override string ToString() { return "a " + base.ToString(); }
}
}
