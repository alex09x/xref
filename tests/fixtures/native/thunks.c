// xref - the fixture thunks.x86_64.dylib: imports that a linker reaches through stubs next to each other (#481)
// Copyright (c) 2026 Alexander Panasenko
//
// Contact: alex@prod.codes
// Author: https://prod.codes/about/
// Project: https://github.com/alex09x/xref
// SPDX-License-Identifier: MIT OR Apache-2.0
//

long apple(long);
long banana(long);
long cherry(long);

long first(long x) { return apple(x) + 1; }
long second(long x) { return banana(x) + 2; }
long third(long x) { return cherry(x) + 3; }
