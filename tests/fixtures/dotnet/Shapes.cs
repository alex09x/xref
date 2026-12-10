// XRef - the source of the .NET fixture Shapes.dll (#343)
// Copyright (c) 2026 Alexander Panasenko
// Contact: alex@prod.codes
// Author: https://prod.codes/about/
// Project: https://github.com/alex09x/xref
// SPDX-License-Identifier: MIT OR Apache-2.0

using System;
using System.Collections.Generic;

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
    }
}
