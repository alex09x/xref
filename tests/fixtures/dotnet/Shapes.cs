// XRef - the source of the .NET fixture Shapes.dll (#343)
// Copyright (c) 2026 Alexander Panasenko
// Contact: alex@prod.codes
// Author: https://prod.codes/about/
// Project: https://github.com/alex09x/xref
// SPDX-License-Identifier: MIT OR Apache-2.0

using System;
using System.Collections.Generic;
using System.Linq;

namespace Xref.Fixture
{
    public interface IShape
    {
        double Area();
    }

    public abstract class Shape : IShape
    {
        protected string name;
        public static int Count;

        protected Shape(string name)
        {
            this.name = name;
            Count++;
        }

        public abstract double Area();

        public override string ToString() => name + ": " + Area().ToString("F2");
    }

    public sealed class Circle : Shape
    {
        private readonly double radius;

        public Circle(double radius) : base("circle") { this.radius = radius; }

        public override double Area() => Math.PI * radius * radius;
    }

    public sealed class Rect : Shape
    {
        private readonly double width;
        private readonly double height;

        public Rect(double width, double height) : base("rect")
        {
            this.width = width;
            this.height = height;
        }

        public override double Area() => width * height;
    }

    public struct Point
    {
        public int X;
        public int Y;

        public long Dot(Point other) => (long)X * other.X + (long)Y * other.Y;
    }

    public static class Program
    {
        public static double Total(IShape[] shapes)
        {
            double total = 0;
            foreach (var shape in shapes)
            {
                total += shape.Area();
            }
            return total;
        }

        public static T First<T>(List<T> items) => items.Count > 0 ? items[0] : default(T);

        public static string Describe(int which, double size)
        {
            Shape shape;
            switch (which)
            {
                case 0:
                    shape = new Circle(size);
                    break;
                case 1:
                    shape = new Rect(size, size * 2);
                    break;
                default:
                    throw new ArgumentOutOfRangeException(nameof(which), "unknown shape");
            }
            try
            {
                return shape.ToString();
            }
            catch (FormatException)
            {
                return "format error";
            }
            finally
            {
                Shape.Count--;
            }
        }

        public static int Main(string[] args)
        {
            var sizes = new List<int> { 3, 4 };
            Console.WriteLine("fixture: " + Describe(args.Length, First(sizes)));
            var point = new Point { X = 1, Y = 2 };
            return (int)(Total(new IShape[] { new Circle(1), new Rect(2, 3) }) + point.Dot(point));
        }

        public static int SumTo(int n)
        {
            int sum = 0;
            for (int i = 0; i < n; i++)
            {
                sum += i;
            }
            return sum;
        }

        public static int Halve(int n)
        {
            int steps = 0;
            while (n > 1)
            {
                n /= 2;
                steps++;
            }
            return steps;
        }

        public static int Longest(string[] words)
        {
            int best = 0;
            foreach (var word in words)
            {
                if (word.Length > best)
                {
                    best = word.Length;
                }
            }
            return best;
        }

        public static int SumList(List<int> items)
        {
            int sum = 0;
            foreach (var item in items)
            {
                sum += item;
            }
            return sum;
        }

        public static string Grade(int score)
        {
            string grade;
            if (score >= 90)
            {
                grade = "high";
            }
            else if (score >= 50)
            {
                grade = "middle";
            }
            else
            {
                grade = "low";
            }
            grade = grade.Trim();
            return grade.ToUpper();
        }

        public static string Name(int day)
        {
            string name;
            switch (day)
            {
                case 0:
                    name = "zero";
                    break;
                case 1:
                    name = "one";
                    break;
                case 2:
                    name = "two";
                    break;
                case 3:
                    name = "three";
                    break;
                default:
                    name = "many";
                    break;
            }
            return name.ToLower();
        }

        public static int Clamp(int value, int limit) => (value > limit ? limit : value) + 1;

        public static int Doubled(List<int> items) => items.Select(x => x * 2).Sum();
    }
}
