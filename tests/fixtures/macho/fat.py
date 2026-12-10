#!/usr/bin/env python3
#
# XRef — writes fat.macho, a universal Mach-O, from two committed thin fixtures
# Copyright (c) 2026 Alexander Panasenko
# Contact: alex@prod.codes
# Author: https://prod.codes/about/
# Project: https://github.com/alex09x/xref
# SPDX-License-Identifier: MIT OR Apache-2.0
#
# The slices are basic.macho (x86_64) and ../arm64/same.arm64.macho (arm64), byte for byte,
# placed at aligned offsets behind a big-endian FAT_MAGIC header, as lipo lays them out. The
# inputs are read, never executed; the output is the same on every run.
from pathlib import Path
import struct

ROOT = Path(__file__).resolve().parent
SLICES = [
    # (thin fixture, cputype, cpusubtype, alignment as a power of two)
    (ROOT / "basic.macho", 0x01000007, 3, 12),
    (ROOT.parent / "arm64" / "same.arm64.macho", 0x0100000C, 0, 14),
]


def main():
    header = struct.pack(">II", 0xCAFEBABE, len(SLICES))
    offset = 8 + 20 * len(SLICES)
    placed = []
    for path, cputype, subtype, align in SLICES:
        data = path.read_bytes()
        assert struct.unpack_from("<II", data) == (0xFEEDFACF, cputype)
        offset = (offset + (1 << align) - 1) & ~((1 << align) - 1)
        header += struct.pack(">IIIII", cputype, subtype, offset, len(data), align)
        placed.append((offset, data))
        offset += len(data)
    out = bytearray(offset)
    out[: len(header)] = header
    for at, data in placed:
        out[at : at + len(data)] = data
    (ROOT / "fat.macho").write_bytes(bytes(out))


if __name__ == "__main__":
    main()
