#!/bin/sh
# XRef - prepare /tmp/xref-demo for the terminal demos (vhs tapes next to this script)
# Copyright (c) 2026 Alexander Panasenko
# Contact: alex@prod.codes
# Author: https://prod.codes/about/
# Project: https://github.com/alex09x/xref
# SPDX-License-Identifier: MIT OR Apache-2.0
#
# The demos read two public binaries:
#   rg            ripgrep 14.1.1, the official x86_64-unknown-linux-musl release (downloaded here)
#   xref.stripped xref at commit 68aa57b built with rustc 1.99.1 for x86_64-unknown-linux-gnu and
#                 stripped with `strip --strip-all` (the home page's target, see docs/index.html);
#                 build it once and put it in /tmp/xref-demo
# The xref release under test must be on PATH. Then, in scripts/terminal_preview:
#   vhs string-to-code.tape; vhs ripgrep.tape; vhs layout.tape
# and copy the PNG and GIF files they write to docs/img.
set -eu
dir=/tmp/xref-demo
mkdir -p "$dir"
cd "$dir"
if [ ! -f rg ]; then
    tarball=ripgrep-14.1.1-x86_64-unknown-linux-musl.tar.gz
    curl -fsSLO "https://github.com/BurntSushi/ripgrep/releases/download/14.1.1/$tarball"
    echo "4cf9f2741e6c465ffdb7c26f38056a59e2a2544b51f7cc128ef28337eeae4d8e  $tarball" | shasum -a 256 -c -
    tar -xzf "$tarball"
    cp ripgrep-14.1.1-x86_64-unknown-linux-musl/rg rg
    rm -r "$tarball" ripgrep-14.1.1-x86_64-unknown-linux-musl
fi
echo "f401154e2393f9002ac77e419f9ee5521c18f4f8cd3e32293972f493ba06fce7  rg" | shasum -a 256 -c -
if [ -f xref.stripped ]; then
    echo "3f3ba3b311f3eca8e26a929285d4fc9ffef4e4b6e8fc015105766180a2a6869d  xref.stripped" | shasum -a 256 -c -
else
    echo "xref.stripped is missing: see the header of this script" >&2
fi
xref -V
