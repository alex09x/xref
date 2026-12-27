// xref - comparisons of numbers in floating point, where a NaN has no order (#534)
// Copyright (c) 2026 Alexander Panasenko
// Contact: alex@prod.codes
// Author: https://prod.codes/about/
// Project: https://github.com/alex09x/xref
// SPDX-License-Identifier: MIT OR Apache-2.0
public static class Reals
{
    public static int Seen;

    public static int Far(double gap, double limit)
    {
        if (gap > limit) { Seen++; return 1; }
        return 0;
    }

    public static int Below(double gap, double limit)
    {
        if (!(gap >= limit)) { Seen++; }
        return Seen;
    }

    public static bool Reached(double gap, double limit) { return gap <= limit; }

    public static bool Missed(double[] gaps, int at) { return !(gaps[at] < 5.0); }

    public static double Walk(double[] steps, double limit)
    {
        double sum = 0;
        int at = 0;
        while (true)
        {
            if (sum > limit) break;
            sum += steps[at++];
        }
        return sum;
    }

    public static double Until(double[] steps, double limit)
    {
        double sum = 0;
        int at = 0;
        while (sum <= limit) sum += steps[at++];
        return sum;
    }

    public static uint Count(uint left, uint right) { return left > right ? left : right + 1; }

    public static float Clamp(float value, float low, float high) { return value < low ? low : value > high ? high : value; }

    public static int Choose(double gap, double limit, bool open)
    {
        if (open && gap < limit || Seen == 3) return 7;
        return 8;
    }

    public static bool Older(double? left, double? right) { return left.Value < right.Value; }

    public static int Joined(double[] gaps, int at, bool open, double limit)
    {
        return (open ? gaps[at] : 2.5) >= limit ? 1 : 0;
    }

    public static int Sign(object a, object b, double x) { return a != b && x != 0 ? 1 : x == 1 ? 2 : 3; }
}
