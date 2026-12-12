#!/usr/bin/env bash
# xref — install a locally built archive with the rendered Homebrew formula
# Copyright (c) 2026 Alexander Panasenko
# Contact: alex@prod.codes
# Author: https://prod.codes/about/
# Project: https://github.com/alex09x/xref
# SPDX-License-Identifier: MIT OR Apache-2.0
set -euo pipefail

archive=${1:?archive path required}
target=${2:?target required}
root=$(cd "$(dirname "$0")/.." && pwd)
archive_dir=$(cd "$(dirname "$archive")" && pwd)
archive="$archive_dir/$(basename "$archive")"
if ! command -v brew >/dev/null && [[ -x /home/linuxbrew/.linuxbrew/bin/brew ]]; then
  eval "$(/home/linuxbrew/.linuxbrew/bin/brew shellenv)"
fi
command -v brew >/dev/null || { echo 'Homebrew is not available on this runner' >&2; exit 1; }
export HOMEBREW_NO_AUTO_UPDATE=1 HOMEBREW_NO_INSTALL_FROM_API=1 HOMEBREW_NO_ANALYTICS=1
tmp=$(mktemp -d)
tap="$(brew --repository)/Library/Taps/xref-ci/homebrew-test"
trap 'rm -rf "$tmp" "$tap"' EXIT
mkdir -p "$tap/Formula"
git -C "$tap" init -q
python3 - "$root" "$archive" "$target" "$tap/Formula/xref.rb" <<'PY'
import hashlib, json, pathlib, re, sys
root, archive, target, formula = map(pathlib.Path, sys.argv[1:])
target = str(target)
version = re.search(r'^version\s*=\s*"([^"]+)"', (root / 'Cargo.toml').read_text(), re.M).group(1)
tag = 'v' + version
sys.path.insert(0, str(root / 'scripts/release'))
import homebrew_formula as hf
names = ['aarch64-apple-darwin', 'x86_64-apple-darwin', 'x86_64-unknown-linux-gnu', 'aarch64-unknown-linux-gnu']
entries = [{'name': f'xref-{tag}-{name}.tar.gz', 'sha256': '0' * 64} for name in names]
match = next(e for e in entries if e['name'] == archive.name)
match['sha256'] = hashlib.sha256(archive.read_bytes()).hexdigest()
manifest = {'tag': tag, 'version': version, 'archives': entries}
text = hf.render(tag, manifest, (root / 'packaging/homebrew/xref.rb.in').read_text())
url = f'{hf.BASE}{tag}/{archive.name}'
if url not in text or target not in archive.name:
    raise SystemExit('formula does not select the local archive')
formula.write_text(text.replace(url, archive.as_uri()))
PY
brew install --formula xref-ci/test/xref
binary="$(brew --prefix xref-ci/test/xref)/bin/xref"
"$binary" -V
"$binary" -b "$root/tests/fixtures/pe/app.exe" stats
brew test xref-ci/test/xref
