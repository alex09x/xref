// XRef - the libraries of the .NET fixture Protector.dll, which ships them only as encrypted resources (#412)
// Copyright (c) 2026 Alexander Panasenko
// Contact: alex@prod.codes
// Author: https://prod.codes/about/
// Project: https://github.com/alex09x/xref
// SPDX-License-Identifier: MIT OR Apache-2.0
//
// build_protector.sh compiles this file three times, as Abacus, Compass and Beacon, each with its
// own symbol defined.
#if ABACUS
namespace Xref.Abacus
{
    public class Counter
    {
        public int Total { get; private set; }

        public void Add(int amount)
        {
            Total += amount;
        }

        public void Reset()
        {
            Total = 0;
        }
    }
}
#endif

#if COMPASS
namespace Xref.Compass
{
    public static class Bearing
    {
        public static int Turn(int from, int by)
        {
            return (from + by) % 360;
        }

        public static int Opposite(int bearing)
        {
            return Turn(bearing, 180);
        }
    }
}
#endif

#if BEACON
namespace Xref.Beacon
{
    public static class Signal
    {
        public static int Strength()
        {
            return 5;
        }
    }
}
#endif
