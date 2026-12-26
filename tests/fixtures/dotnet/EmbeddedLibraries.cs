// XRef - the libraries of the Embedded fixture: Ledger, Routing and Weights are packed into its resources, Spare is not (#412)
// Copyright (c) 2026 Alexander Panasenko
// Contact: alex@prod.codes
// Author: https://prod.codes/about/
// Project: https://github.com/alex09x/xref
// SPDX-License-Identifier: MIT OR Apache-2.0
//
// build_embedded.sh compiles each library from the part of this file under its symbol (LEDGER,
// ROUTING, WEIGHTS, SPARE) into its own assembly. Only Routing references Weights.
using System.Collections.Generic;

#if LEDGER
namespace Xref.Ledger
{
    public sealed class Entry
    {
        public Entry(string name, int amount)
        {
            Name = name;
            Amount = amount;
        }

        public string Name { get; }
        public int Amount { get; }
    }

    public sealed class Book
    {
        private readonly List<Entry> entries = new List<Entry>();

        public int Total { get; private set; }

        public void Post(Entry entry)
        {
            entries.Add(entry);
            Total += entry.Amount;
        }

        public Entry Largest()
        {
            Entry best = null;
            foreach (Entry entry in entries)
            {
                if (best == null || entry.Amount > best.Amount)
                {
                    best = entry;
                }
            }
            return best;
        }
    }
}
#endif

#if ROUTING
namespace Xref.Routing
{
    public sealed class Graph
    {
        private readonly List<int>[] edges;

        public Graph(int nodes)
        {
            edges = new List<int>[nodes];
            for (int i = 0; i < nodes; i++)
            {
                edges[i] = new List<int>();
            }
        }

        public int Nodes => edges.Length;

        public int Cost(int hops) => Xref.Weights.Table.PerHop * hops;

        public void Connect(int from, int to)
        {
            edges[from].Add(to);
            edges[to].Add(from);
        }

        public IReadOnlyList<int> Neighbours(int node) => edges[node];
    }

    public static class Planner
    {
        public static int Hops(Graph graph, int from, int to)
        {
            var distance = new int[graph.Nodes];
            for (int i = 0; i < distance.Length; i++)
            {
                distance[i] = -1;
            }
            var queue = new Queue<int>();
            distance[from] = 0;
            queue.Enqueue(from);
            while (queue.Count > 0)
            {
                int node = queue.Dequeue();
                foreach (int next in graph.Neighbours(node))
                {
                    if (distance[next] < 0)
                    {
                        distance[next] = distance[node] + 1;
                        queue.Enqueue(next);
                    }
                }
            }
            return distance[to];
        }
    }
}
#endif

#if WEIGHTS
namespace Xref.Weights
{
    public static class Table
    {
        public static int PerHop => new int[] { 3, 5, 8 }[1];
    }
}
#endif

#if SPARE
namespace Xref.Spare
{
    public static class Tally
    {
        public static int Count() => 3;
    }
}
#endif
