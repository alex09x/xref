/*
 * XRef — .NET fixture: values that wait on the stack, branches that end a try block, calls into
 * generic classes, and enums with their constants (#446, #447, #448, #449)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

using System;
using System.Collections.Generic;

namespace Xref.Order
{
    public enum Kind { None = 0, Trade = 12, Depth = 13, Ticker = 14, Candle = 15, Book = 61 }

    [Flags]
    public enum Rights : byte { None = 0, Read = 1, Write = 2, Admin = 4 }

    public static class Limits
    {
        public const int Retries = 5;
        public const string Name = "order \"book\"";
        public const Kind Default = Kind.Depth;
        public const bool Strict = true;
        public const char Mark = 'x';
        public const double Ratio = 2.0;
        public const string Nothing = null;
        public const ulong Mask = 0xffffffffffffffff;
    }

    /// The last statement of a try block branches (#446).
    public class Handler
    {
        private readonly List<long> queue = new List<long>();
        private double mean;
        private long at;
        private long sum;

        private void OnMark(string text) { Console.WriteLine("mark " + text); }
        private void OnTicker(string text) { Console.WriteLine("ticker " + text); }

        public void Dispatch(string kind, string body)
        {
            try
            {
                if (kind == "mark") OnMark(body);
                else if (kind == "ticker") OnTicker(body);
            }
            catch (Exception error) { Console.WriteLine(error.Message); }
        }

        public void Update(long now)
        {
            try
            {
                if (queue.Count > 0) { mean = (double)(sum / queue.Count); at = now; }
                else { mean = 0.0; at = now; }
            }
            catch (Exception error) { Console.WriteLine(error.Message); }
        }

        public void Loop(Queue<string> source)
        {
            int miss = 0;
            while (miss < 5)
            {
                try
                {
                    if (source.Count > 0) { OnMark(source.Dequeue()); miss = 0; }
                    else { miss++; System.Threading.Thread.Sleep(1); }
                }
                catch (Exception error) { Console.WriteLine(error.Message); }
            }
        }

        public string Find(Dictionary<string, int> known, int wanted)
        {
            string found = null;
            foreach (KeyValuePair<string, int> pair in known)
            {
                if (pair.Value == wanted)
                {
                    found = pair.Key;
                    break;
                }
            }
            return found + at + mean;
        }
    }

    /// Values loaded before a statement changes what they were read from (#447).
    public class Waiting
    {
        private readonly byte[] bytes = new byte[16];
        private readonly List<string> names = new List<string>();
        private int count;
        private byte[] buffer = new byte[4];

        public void Append(byte value) { bytes[count++] = value; }

        public static void Fill(int[] items, int first)
        {
            int index = 0;
            while (index < items.Length) items[index++] = first--;
        }

        public byte[] Take()
        {
            byte[] old = buffer;
            buffer = null;
            return old;
        }

        public int Next()
        {
            int before = count;
            count = 0;
            return before;
        }

        public bool Same()
        {
            // The first call runs before the second, which moves the reader on.
            return Read() == Skip(Read());
        }

        private int Read() { return bytes[count++]; }

        private int Skip(int by)
        {
            count += by;
            return count;
        }

        public void Named(string text)
        {
            // Nothing the initializer does changes the list: no temporary is needed.
            names.Add(string.Join(",", new[] { text, text.Trim() }));
        }

        public string Text(string given) { return given ?? names[0]; }
    }

    /// Code calls the methods of a generic class through its instances (#448).
    public class Box<T>
    {
        private T value;
        public Box(T first) { value = first; }
        public T Get() { return value; }
        public void Restart(int times) { Console.WriteLine(times); }
        public void Restart(string why) { Console.WriteLine(why); }
        public void Set(T next) { value = next; }
    }

    /// Constants next to values of an enum type (#449).
    public class Feed
    {
        private Kind kind;
        private Rights rights;

        public Kind Current() { return kind; }

        public string Test(Kind asked)
        {
            if (asked == Kind.Depth) return "asked";
            if (kind != Kind.Book) return "kept";
            if (Current() == (Kind)7) return "other";
            if (kind == Kind.None) return "none";
            return (rights & (Rights.Write | Rights.Admin)) != 0 ? "may" : "may not";
        }

        public int Switch(Kind asked)
        {
            switch (asked)
            {
                case Kind.Trade: return 1;
                case Kind.Depth: return 20;
                case Kind.Ticker: return 300;
                case Kind.Candle: return 4000;
                default: return 0;
            }
        }

        public void Set(Kind next, Rights given) { kind = next; rights = given; }
    }

    public static class Program
    {
        public static void Main()
        {
            Box<int> box = new Box<int>(3);
            box.Restart(box.Get());
            box.Restart("again");
            Box<string> text = new Box<string>("a");
            text.Restart(2);
            text.Set(text.Get());
            Handler handler = new Handler();
            handler.Dispatch("mark", "x");
            handler.Update(1);
            handler.Loop(new Queue<string>());
            handler.Find(new Dictionary<string, int>(), 3);
            Waiting waiting = new Waiting();
            waiting.Append(1);
            Waiting.Fill(new int[3], 9);
            waiting.Take();
            waiting.Next();
            waiting.Same();
            waiting.Named("a ");
            waiting.Text(null);
            Feed feed = new Feed();
            feed.Set(Limits.Default, Rights.Read);
            Console.WriteLine(feed.Test(Kind.Ticker) + feed.Switch(Kind.Candle));
        }
    }
}
