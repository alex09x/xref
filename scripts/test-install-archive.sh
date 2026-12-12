#!/usr/bin/env bash
# xref — exercise the Unix installer with a locally built release archive
# Copyright (c) 2026 Alexander Panasenko
# Contact: alex@prod.codes
# Author: https://prod.codes/about/
# Project: https://github.com/alex09x/xref
# SPDX-License-Identifier: MIT OR Apache-2.0
set -euo pipefail

archive=${1:?archive path required}
expected_target=${2:?target required}
root=$(cd "$(dirname "$0")/.." && pwd)
archive_dir=$(cd "$(dirname "$archive")" && pwd)
name=$(basename "$archive")
tag=${name#xref-}; tag=${tag%%-*}
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
mkdir -p "$tmp/bin" "$tmp/install"
cat > "$tmp/bin/curl" <<'EOF'
#!/bin/sh
out=; url=
while [ "$#" -gt 0 ]; do
    case "$1" in -o) out=$2; shift ;; https://*) url=$1 ;; esac
    shift
done
[ -n "$out" ] && [ -n "$url" ] || exit 1
cp "$XREF_TEST_ARCHIVE_DIR/${url##*/}" "$out"
EOF
chmod 755 "$tmp/bin/curl"
actual=$(XREF_INSTALL_TEST_SOURCE=1 sh -c '. "$1"; target' sh "$root/docs/install.sh")
[ "$actual" = "$expected_target" ] || { echo "selected $actual, expected $expected_target" >&2; exit 1; }
PATH="$tmp/bin:$PATH" XREF_TEST_ARCHIVE_DIR="$archive_dir" XREF_VERSION="$tag" \
    XREF_INSTALL_DIR="$tmp/install" sh "$root/docs/install.sh"
"$tmp/install/xref" -V
"$tmp/install/xref" -b "$root/tests/fixtures/pe/app.exe" stats
