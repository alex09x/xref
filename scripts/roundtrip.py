#!/usr/bin/env python3
# xref - compile random C functions, list them, compile the listings again and compare the results
# Copyright (c) 2026 Alexander Panasenko
# Contact: alex@prod.codes
# Author: https://prod.codes/about/
# Project: https://github.com/alex09x/xref
# SPDX-License-Identifier: MIT OR Apache-2.0
"""roundtrip.py [KIND] XREF COUNT SEED [ARCH...]   list COUNT random functions and compare what they compute
roundtrip.py [KIND] --source COUNT SEED         print the source alone (tests/fixtures/native: mixed.c, memory.c,
                                                numbers.c and extended.c)

The functions mix the widths and the signs of integers. KIND is one of
  --memory      they work with a structure behind a pointer
  --numbers     they compute in floating point
  --extended    they compute with the 80 bits of a `long double`: x86-64 code only, which also has to run here
  --flow        they nest `switch`, `goto`, loops and divisions by constants
  --flow-memory they do that with a structure behind a pointer

Needs clang and ld.lld. A function that differs prints with its first pair of arguments, the result of the
source and that of the listing, and then as C and as its listing. The exit status says whether one does; a
listing that does not compile, or has an instruction that is left as a comment, is only counted.

A result of `--numbers` that differs only in the sign of a zero can come from the compiler. The source runs as
clang compiles it with -O1, and its -O0 code can give the other zero for the same function."""

import collections
import platform
import re
import struct
import subprocess
import sys
import tempfile
from pathlib import Path

from roundtrip_flow import Flow, FlowMemory
from roundtrip_sources import KINDS, source

KINDS["flow"] = Flow
KINDS["flow-memory"] = FlowMemory

HEADER = Path(__file__).resolve().parent.parent / "tests" / "fixtures" / "native"
FLAGS = "-ffreestanding -fwrapv -w -fno-vectorize -fno-slp-vectorize -fno-unroll-loops -fno-math-errno".split()
FLAGS += ["-ffp-contract=off"]
# A listing assigns addresses and numbers to each other as the code does.
COMPILE = "-O0 -w -fwrapv -fno-strict-aliasing -ffp-contract=off -Wno-int-conversion".split()
COMPILE += ["-Wno-incompatible-pointer-types"]

# The code of the listings runs as x86-64 code when only that has the type they compute with.
HOST = ["-arch", "x86_64"] if (sys.platform, platform.machine()) == ("darwin", "arm64") else []


def run(command, folder, check=True):
    done = subprocess.run(command, cwd=folder, check=False, capture_output=True, text=True)
    if check and done.returncode:
        sys.exit(f"{' '.join(map(str, command))}\n{done.stderr}")
    return done


def wrapper(kind, number, listing, arch):
    """The listing under another name, called with two arguments."""
    body = re.sub(rf"\bt{number}\(", f"x_{number}(", listing)
    body = re.sub(r"\b(case -?\w+) \(0x[0-9a-f]+\):", r"\1:", body)
    ty = body.split(" ", 1)[0]
    returned, parameters = kind.SIGNATURE
    # `int f()` and `u64 f()` with a value of 32 bits are the same code.
    low = f"(u{ty[1:]})" if ty in ("i8", "i16", "i32") else ""
    names = re.findall(r"\b(arg_\w+)\b", body[: body.index("{")])
    given = ", ".join(kind.ARGUMENTS.get(name, "0") for name in names)
    call = f"return ({returned}){low}x_{number}({given});"
    none = body.startswith("void ") and not body.startswith("void *")
    if kind.ARCHS == ("x86_64",) and none:
        call = f"x_{number}({given}); return 0;"
    if none and arch == "aarch64":
        # `ret` alone returns the first argument, which has the register of the result.
        call = f"x_{number}({given}); return {kind.ARGUMENTS['arg_0']};"
    return f"static {body}\nstatic {returned} w_{number}({parameters}) {{ {call} }}\n"


def constants(program):
    """The segments of an ELF file as a C array, and the address of its first byte."""
    data, parts = program.read_bytes(), []
    table, (size, count) = struct.unpack_from("<Q", data, 32)[0], struct.unpack_from("<HH", data, 54)
    for at in range(table, table + size * count, size):
        kind, _, offset, address, _, length = struct.unpack_from("<IIQQQQ", data, at)
        if kind == 1:
            parts.append((address, data[offset : offset + length]))
    first, last = min(address for address, _ in parts), max(address + len(part) for address, part in parts)
    image = bytearray(last - first)
    for address, part in parts:
        image[address - first : address - first + len(part)] = part
    text = ",".join(map(str, image))
    return f"static const _Alignas(16) u8 image[] = {{{text}}};\n", range(first, last)


def compare(xref, folder, kind, count, arch, level):
    host = HOST if len(kind.ARCHS) == 1 else []
    name = f"{arch}{level}"
    triple = f"--target={arch}-unknown-linux-gnu"
    run(["clang", triple, level, *FLAGS, "-fasynchronous-unwind-tables", "-c", "f.c", "-o", f"{name}.o"], folder)
    run(["ld.lld", "-static", "--eh-frame-hdr", "--build-id=none", "-e", "0", f"{name}.o", "-o", name], folder)
    symbols = run([xref, "-b", name, "sym", ""], folder).stdout
    places = {int(n): at for at, n in re.findall(r"^(0x[0-9a-f]+)\s+t(\d+)\b", symbols, re.M)}
    include, good, refused = f'#include "{HEADER / "roundtrip.h"}"\n', {}, collections.defaultdict(list)
    image, addresses = constants(folder / name)
    placed = lambda at: f"{at[1]}((u64)image + {int(at[2], 16) - addresses[0]})"
    for number in range(count):
        text = run([xref, "-b", name, "c", places[number]], folder).stdout
        listing = wrapper(kind, number, text[text.index("*/") + 2 :].strip(), arch)
        # `((f64 *)0x200300)[flag]` reads a constant, and `ptr_1 = 0x200300;` leads to one.
        in_data = lambda at: placed(at) if int(at[2], 16) in addresses else at[0]
        # So does a variable that an address starts with.
        pages = set(re.findall(r"\*\)\((\w+) \+", listing))
        page = lambda at: f"{at[1]} = {placed(at)[len(at[1]) :]}" if at[1] in pages and int(at[2], 16) in addresses else at[0]
        listing = re.sub(r"\b(v_\d+) = (0x[0-9a-f]+)(?=;)", page, listing)
        listing = re.sub(r"(\*\)\((?:\w+ \+ |\(.*? (?:<< \d|\* \d+)\)? \+ )?|\*\)|\bptr_\d+ = )(0x[0-9a-f]+)\b", in_data, listing)
        (folder / "one.c").write_text(f"{include}extern const u8 image[];\n{listing}")
        errors = run(["clang", *host, "-fsyntax-only", *COMPILE, "one.c"], folder, check=False).stderr
        left = re.search(r"/\* (?!callers|table|truncates|rounds|after)([a-z][a-z0-9.]+) [^*]*(?:,|\[)[^*]*\*/", listing)
        if errors:
            refused[(re.findall(r"error: ([^\n]*)", errors) or ["?"])[0][:70]].append(f"t{number}")
        elif left:
            refused[f"left as a comment: {left[1]}"].append(f"t{number}")
        else:
            good[number] = listing
    returned, parameters = kind.SIGNATURE
    calls = "".join(f"  {kind.COMPARE}({n}, t{n}, w_{n});\n" for n in good)
    declared = "".join(f"{returned} t{n}({parameters});\n" for n in good)
    (folder / "all.c").write_text(f"{include}{image}{declared}{''.join(good.values())}int main(void) {{\n{calls}}}\n")
    run(["clang", *host, *COMPILE, "all.c", "truth.o", "-lm", "-o", "all"], folder)
    wrong = run(["./all"], folder).stdout.splitlines()
    print(f"{arch} {level}: {len(good)} of {count} listings compile, {len(wrong)} compute something else")
    for reason, names in refused.items():
        print(f"  {', '.join(names)}: {reason}")
    text = (folder / "f.c").read_text()
    for line in wrong:
        number = int(line.split(" ", 1)[0])
        function = re.search(rf"^{returned} t{number}\(.*?^}}", text, re.M | re.S)
        print(f"  {line}\n{function[0]}\n{good[number]}")
    return len(wrong)


def main():
    given = sys.argv[1:]
    name = given.pop(0)[2:] if given and given[0].startswith("--") and given[0][2:] in KINDS else "integers"
    if len(given) < 3:
        sys.exit(__doc__)
    count, seed = int(given[1]), int(given[2])
    if given[0] == "--source":
        sys.stdout.write(source(name, count, seed))
        return 0
    xref = str(Path(given[0]).resolve())
    with tempfile.TemporaryDirectory() as made:
        folder = Path(made)
        (folder / "f.c").write_text(source(name, count, seed))
        kind = KINDS[name]
        host = HOST if len(kind.ARCHS) == 1 else []
        run(["clang", *host, "-O1", *FLAGS, "-c", "f.c", "-o", "truth.o"], folder)
        archs = given[3:] or kind.ARCHS
        wrong = [compare(xref, folder, kind, count, arch, level) for arch in archs for level in ("-O0", "-O1", "-O2")]
    return 1 if any(wrong) else 0


if __name__ == "__main__":
    sys.exit(main())
