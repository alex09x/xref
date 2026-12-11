// XRef - C# async methods as the C# compiler emits them: one state machine struct per method with await (#415)
// Copyright (c) 2026 Alexander Panasenko
// Contact: alex@prod.codes
// Author: https://prod.codes/about/
// Project: https://github.com/alex09x/xref
// SPDX-License-Identifier: MIT OR Apache-2.0
//
// Each async method becomes a nested struct <Name>d__N whose MoveNext dispatches on <>1__state and
// suspends at each await through the method builder. `c` of each MoveNext reads as the async
// method again. build_async.sh builds Async.dll without a PDB.
using System;
using System.Threading.Tasks;

namespace Xref.Async
{
    public sealed class Worker
    {
        private readonly int bias;

        public Worker(int bias) { this.bias = bias; }

        public static Task<int> Fetch(int value) => Task.FromResult(value * 2);

        public static Task Pause() => Task.CompletedTask;

        public static ValueTask<int> FetchValue(int value) => new ValueTask<int>(value + 1);

        // One await of Task<int>.
        public async Task<int> Single(int value)
        {
            int result = await Fetch(value);
            return result + bias;
        }

        // Two awaits in sequence with a local kept across them.
        public static async Task<int> Sequence(int first)
        {
            int left = await Fetch(first);
            int right = await Fetch(left);
            return left + right;
        }

        // An await in a loop.
        public static async Task<int> Loop(int count)
        {
            int sum = 0;
            for (int i = 0; i < count; i++)
            {
                int part = await Fetch(i);
                sum += part;
            }
            return sum;
        }

        // An await inside try/catch.
        public static async Task<int> Guarded(int value)
        {
            try
            {
                int result = await Fetch(value);
                return result;
            }
            catch (InvalidOperationException)
            {
                return -1;
            }
        }

        // An await inside try/finally.
        public static async Task Cleanup(int value)
        {
            try
            {
                await Fetch(value);
            }
            finally
            {
                Console.WriteLine("done");
            }
        }

        // ConfigureAwait(false).
        public static async Task<int> Configured(int value)
        {
            int result = await Fetch(value).ConfigureAwait(false);
            return result;
        }

        // A ValueTask<int> method.
        public static async ValueTask<int> Valued(int value)
        {
            int result = await FetchValue(value);
            return result * 3;
        }

        // An async void method.
        public static async void Fire(int value)
        {
            await Pause();
            Console.WriteLine(value);
        }

        // An await that returns a string.
        public static async Task<string> Label(int value)
        {
            int result = await Fetch(value);
            return "value " + result.ToString();
        }

        // Not async: prints as it is.
        public static int Plain(int value)
        {
            return value + 7;
        }

        public static void Main()
        {
            Console.WriteLine(new Worker(1).Single(2).Result);
        }
    }
}
