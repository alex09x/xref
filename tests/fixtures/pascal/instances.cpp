// xref - the fixture instances.dwarf.x86_64.elf: such a name in DWARF (#501)
// Copyright (c) 2026 Alexander Panasenko
//
// Contact: alex@prod.codes
// Author: https://prod.codes/about/
// Project: https://github.com/alex09x/xref
// SPDX-License-Identifier: MIT OR Apache-2.0
//

struct TLIST$1$CRC5A3C21F7 {
    long count, items[8];
    void Add(long n) { items[count++] = n; }
};
extern "C" long report(TLIST$1$CRC5A3C21F7 &list) { list.Add(7); return list.count; }
