// XRef - the libraries of the .NET fixture Packed.dll, which ships them inside a packed container (#412)
// Copyright (c) 2026 Alexander Panasenko
// Contact: alex@prod.codes
// Author: https://prod.codes/about/
// Project: https://github.com/alex09x/xref
// SPDX-License-Identifier: MIT OR Apache-2.0
//
// build_packed.sh compiles this file three times, as Lathe, Prism and Quill, each with its own
// symbol defined.
#if LATHE
namespace Xref.Lathe
{
    public class Spindle
    {
        public int Speed { get; private set; }

        public void Turn(int step)
        {
            Speed += step;
        }

        public void Stop()
        {
            Speed = 0;
        }
    }
}
#endif

#if PRISM
namespace Xref.Prism
{
    public static class Beam
    {
        public static int Split(int width)
        {
            return width / 3;
        }
    }
}
#endif

#if QUILL
namespace Xref.Quill
{
    public static class Ink
    {
        public static int Drop()
        {
            return 7;
        }
    }
}
#endif
