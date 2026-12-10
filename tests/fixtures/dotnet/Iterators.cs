// XRef - C# iterators as the C# compiler emits them: one state machine class per method with yield return (#399)
// Copyright (c) 2026 Alexander Panasenko
// Contact: alex@prod.codes
// Author: https://prod.codes/about/
// Project: https://github.com/alex09x/xref
// SPDX-License-Identifier: MIT OR Apache-2.0
//
// Each method with `yield return` becomes a nested class <Name>d__N whose MoveNext dispatches on
// <>1__state. `c` of each MoveNext reads as the iterator again. build_iterators.sh builds
// Iterators.dll without a PDB.
using System.Collections.Generic;

namespace Xref.Iterators
{
    public sealed class Source
    {
        private readonly int step;

        public Source(int step) { this.step = step; }

        // A loop with a conditional yield.
        public IEnumerable<int> Multiples(int limit)
        {
            for (int i = 0; i < limit; i++)
            {
                if (i % step == 0)
                {
                    yield return i;
                }
            }
        }

        // Two yields in sequence.
        public static IEnumerable<int> Pair(int first)
        {
            yield return first;
            yield return first + 100;
        }

        // A yield inside a nested loop.
        public static IEnumerable<int> Grid(int rows, int columns)
        {
            for (int row = 0; row < rows; row++)
            {
                for (int column = 0; column < columns; column++)
                {
                    yield return row * columns + column;
                }
            }
        }

        // An early yield break.
        public static IEnumerable<int> Until(int stop)
        {
            int value = 1;
            while (true)
            {
                if (value > stop)
                {
                    yield break;
                }
                yield return value;
                value *= 3;
            }
        }

        // A foreach over a parameter: the enumerator is disposed in a finally.
        public static IEnumerable<int> Doubled(IEnumerable<int> values)
        {
            foreach (int value in values)
            {
                yield return value * 2;
            }
        }

        // An iterator of strings.
        public static IEnumerable<string> Words(int count)
        {
            yield return "start";
            for (int i = 0; i < count; i++)
            {
                yield return "word";
            }
            yield return "end";
        }
    }

    public static class Program
    {
        public static void Main(string[] args)
        {
            Source source = new Source(3);
            int total = 0;
            foreach (int value in source.Multiples(10)) { total += value; }
            foreach (int value in Source.Pair(args.Length)) { total += value; }
            foreach (int value in Source.Grid(2, 3)) { total += value; }
            foreach (int value in Source.Until(50)) { total += value; }
            foreach (int value in Source.Doubled(new[] { 1, 2 })) { total += value; }
            foreach (string word in Source.Words(2)) { total += word.Length; }
            System.Console.WriteLine(total);
        }
    }
}
