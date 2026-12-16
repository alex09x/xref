#!/usr/bin/env python3
# XRef — fixture: build same.rs for x86-64 Linux, aarch64 Linux and arm64 macOS
# Copyright (c) 2026 Alexander Panasenko
# Contact: alex@prod.codes
# Author: https://prod.codes/about/
# Project: https://github.com/alex09x/xref
# SPDX-License-Identifier: MIT OR Apache-2.0

"""Compile tests/fixtures/arm64/same.rs three times, plt.rs and dyn.rs once; nothing is run.

Run from the repository root on an arm64 Mac with the rustup targets
x86_64-unknown-linux-musl, aarch64-unknown-linux-gnu and aarch64-apple-darwin.
The Linux programs are linked by rust-lld without a C library, as static PIE, so
their pointers are relocated like those of an ordinary position-independent program.
"""

from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parents[3]
SOURCE = Path("tests/fixtures/arm64/same.rs")
COMMON = ["-C", "panic=abort", "-C", "opt-level=1", "-C", "strip=debuginfo", "-C", "codegen-units=1"]
LINUX = ["-C", "linker=rust-lld", "-C", "linker-flavor=ld.lld",
         "-C", "relocation-model=pie", "-C", "force-unwind-tables=yes", "-C", "link-arg=-pie",
         "-C", "link-arg=--no-dynamic-linker", "-C", "link-arg=-e", "-C", "link-arg=_start"]
BUILDS = {
    # musl would add its own start files; there is no C library here.
    "same.x86_64.elf": ["--target", "x86_64-unknown-linux-musl", "-C", "link-self-contained=no", *LINUX],
    "same.aarch64.elf": ["--target", "aarch64-unknown-linux-gnu", *LINUX],
    # rustc links a no_std program with -nodefaultlibs; dyld still needs libSystem.
    "same.arm64.macho": ["--target", "aarch64-apple-darwin", "-C", "link-arg=-lSystem"],
}


def build(argv, output):
    subprocess.run(["rustc", "--edition", "2024", *argv, "-o", str(output)], check=True, cwd=ROOT)
    print(output, (ROOT / output).stat().st_size)


def main():
    for name, flags in BUILDS.items():
        build(["--crate-type", "bin", *COMMON, *flags, str(SOURCE)], SOURCE.parent / name)
    # A shared object whose call to `getpid` goes through a PLT entry and a JUMP_SLOT relocation.
    plt = ["--crate-type", "cdylib", *COMMON, "--target", "aarch64-unknown-linux-gnu", "-C", "linker=rust-lld",
           "-C", "linker-flavor=ld.lld", "-C", "force-unwind-tables=yes", str(SOURCE.parent / "plt.rs")]
    build(plt, SOURCE.parent / "plt.aarch64.so")
    # A call through a `&dyn Trait`, optimized as a release build would be (issue #422).
    dyn = ["--crate-type", "bin", *COMMON[:2], "-C", "opt-level=3", *COMMON[4:],
           "--target", "aarch64-apple-darwin", "-C", "link-arg=-lSystem", str(SOURCE.parent / "dyn.rs")]
    build(dyn, SOURCE.parent / "dyn.arm64.macho")


if __name__ == "__main__":
    main()
