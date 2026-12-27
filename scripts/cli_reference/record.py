#!/usr/bin/env python3
# XRef — refresh the generated parts of the command reference pages (docs/cli/*.md)
# Copyright (c) 2026 Alexander Panasenko
# Contact: alex@prod.codes
# Author: https://prod.codes/about/
# Project: https://github.com/alex09x/xref
# SPDX-License-Identifier: MIT OR Apache-2.0
"""Run the examples written in docs/cli/*.md with a given xref binary and write their output back.

    record.py --xref ./xref --inputs DIR [PAGE.md ...]

The Markdown pages are the only source. Hand-written prose is kept; these blocks are rewritten:

    <!-- xref:usage refs -->     ... <!-- /xref -->   usage line from `xref refs --help`
    <!-- xref:options refs -->   ... <!-- /xref -->   arguments and options from `xref refs --help`
    <!-- xref:run max=40 -->     ... <!-- /xref -->   the block's first `$ xref ...` command, run in DIR;
                                                      its stdout and stderr replace the rest of the block
    <!-- xref:provenance -->     ... <!-- /xref -->   tool, host and input binaries

Examples run in DIR, which holds the public input binaries listed in INPUTS. Never point an example
at a private binary: the output is published.
"""

import argparse
import re
import shlex
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
CLI = ROOT / "docs" / "cli"
INPUTS = {
    "rg": "`rg` = ripgrep 14.1.1 (official stripped release)",
    "xref.stripped": "`xref.stripped` = a stripped xref build (the binary of the home-page examples)",
    "xref-v0.0.2.stripped": "`xref-v0.0.2.stripped` = stripped xref 0.0.2",
    "xref-0.4.0": "`xref-0.4.0` = the xref 0.4.0 Linux release binary (not stripped)",
    "xref-0.6.0": "`xref-0.6.0` = a release-profile build of xref 0.6.0 for x86_64-unknown-linux-gnu (not stripped)",
    "xref-0.7.0": "`xref-0.7.0` = a release-profile build of xref 0.7.0 for x86_64-unknown-linux-gnu (not stripped)",
    "uv": "`uv` = uv 0.13.7 (official x86_64-unknown-linux-gnu release, built with cargo-auditable)",
    "gh": "`gh` = GitHub CLI 2.103.3 (official linux_amd64 release, a static Go binary)",
    "same.aarch64.elf": "`same.aarch64.elf` = tests/fixtures/arm64/same.aarch64.elf, `same.rs` built for aarch64 Linux",
    "same.arm64.macho": "`same.arm64.macho` = tests/fixtures/arm64/same.arm64.macho, `same.rs` built for arm64 macOS",
    "dyn.arm64.macho": "`dyn.arm64.macho` = tests/fixtures/arm64/dyn.arm64.macho, `dyn.rs` built optimized for arm64 macOS",
    "shapes.x86_64.elf": "`shapes.x86_64.elf` = tests/fixtures/pascal/shapes.x86_64.elf, `shapes.pas` built with Free Pascal 3.2.2 and copied without `.symtab`",
    "items.x86_64.elf": "`items.x86_64.elf` = tests/fixtures/pascal/items.x86_64.elf, `items.pas` built with Free Pascal 3.2.2 and copied without `.symtab`",
    "records.x86_64.elf": "`records.x86_64.elf` = tests/fixtures/pascal/records.x86_64.elf, `records.s` assembled with clang and linked with lld",
    "globals.x86_64.elf": "`globals.x86_64.elf` = tests/fixtures/absolute/globals.x86_64.elf, `globals.s` assembled with clang and linked with lld",
    "callsite": "`callsite` = tests/fixtures/callsite.c built with `cc -O2 -g -U_FORTIFY_SOURCE -fno-builtin`",
    "callsite.xprof": "`callsite.xprof` = a 1.5 s `xref live profile` of `callsite 400000000`",
    "focus": "`focus` = tests/fixtures/focus.c built with `cc -O2 -g -fno-builtin`",
    "byte_table": "`byte_table` = tests/fixtures/byte_table.c built with `cc -O2`",
    "many": "`many` = tests/fixtures/many_functions.c built with `cc -O2 -g`",
    "blocks": "`blocks` = tests/fixtures/blocks.c built with `cc -O2 -g`",
    "blocks-faster": "`blocks-faster` = the same source built with `cc -O2 -g -DFASTER`",
    "blocks.xprof": "`blocks.xprof` = a 2 s `xref live profile` of `blocks`",
    "blocks-faster.xprof": "`blocks-faster.xprof` = a 2 s `xref live profile` of `blocks-faster`",
    "blocks.log": "`blocks.log` = what `blocks` printed while it was recorded",
    "blocks-faster.log": "`blocks-faster.log` = what `blocks-faster` printed while it was recorded",
    "many-slower": "`many-slower` = the same source built with `cc -O2 -g -DSLOWER=17`",
    "many.xprof": "`many.xprof` = a 2 s `xref live profile` of `many`",
    "many-slower.xprof": "`many-slower.xprof` = a 2 s `xref live profile` of `many-slower`",
    "focus.xprof": "`focus.xprof` = a 2 s `xref live profile` of `focus`",
    "events": "`events` = tests/fixtures/events.c built with `cc -O2 -g`",
    "events.xprof": "`events.xprof` = a 2 s `xref live profile` of `events` with `--event cycles --event cache-misses --event instructions`",
    "app.exe": "`app.exe` = tests/fixtures/pe/app.exe, `app.c` built for Windows x86-64 with clang 18 and lld-link",
    "Shapes.dll": "`Shapes.dll` = tests/fixtures/dotnet/Shapes.dll, `Shapes.cs` built with the .NET 7 SDK (7.0.317), read with its portable PDB `Shapes.pdb`",
    "app.i386.elf": "`app.i386.elf` = tests/fixtures/i386/app.elf, `app.c` built for i686 Linux with clang 20 and ld.lld",
    "Plain.dll": "`Plain.dll` = tests/fixtures/dotnet/Plain.dll, `Plain.cs` built with the .NET 7 SDK (7.0.317), read with its portable PDB `Plain.pdb`",
    "Async.dll": "`Async.dll` = tests/fixtures/dotnet/Async.dll, `Async.cs` built with the .NET 7 SDK (7.0.317), no PDB",
    "Flow.dll": "`Flow.dll` = tests/fixtures/dotnet/Flow.dll, `Flow.cs` built with the csc of Mono 6.12",
    "Members.dll": "`Members.dll` = tests/fixtures/dotnet/Members.dll, `Members.cs` built with the csc of Mono 6.12",
    "code.x86_64.elf": "`code.x86_64.elf` = tests/fixtures/native/code.x86_64.elf, `code.c` built for Linux x86-64 with clang and lld",
    "queue.x86_64.elf": "`queue.x86_64.elf` = tests/fixtures/native/queue.x86_64.elf, `queue.c` built for Linux x86-64 with clang and lld",
    "ops.x86_64.so": "`ops.x86_64.so` = tests/fixtures/native/ops.x86_64.so, `ops.c` built for Linux x86-64 with clang and lld",
    "simd.x86_64.elf": "`simd.x86_64.elf` = tests/fixtures/native/simd.x86_64.elf, `simd.c` built for Linux x86-64 with clang and lld",
    "strings.x86_64.elf": "`strings.x86_64.elf` = tests/fixtures/native/strings.x86_64.elf, `strings.c` built for Linux x86-64 with clang and lld",
    "calls.x86_64.elf": "`calls.x86_64.elf` = tests/fixtures/native/calls.x86_64.elf, `calls.c` built for Linux x86-64 with clang and lld",
    "widths.x86_64.elf": "`widths.x86_64.elf` = tests/fixtures/native/widths.x86_64.elf, `widths.c` built for Linux x86-64 with clang and lld",
    "JitBodies.dll": "`JitBodies.dll` = tests/fixtures/dotnet/JitBodies.dll, `JitBodies.cs` built with the .NET 7 SDK (7.0.317) and its method bodies replaced by stubs by `build_jit_bodies.sh`",
    "Packed.dll": "`Packed.dll` = tests/fixtures/dotnet/Packed.dll, `Packed.cs` and `PackedLibraries.cs` built with the .NET 7 SDK (7.0.317) and packed by `build_packed.sh`",
}
BLOCK = re.compile(r"(<!-- xref:(usage|options|run|provenance)([^>]*?) -->\n)(.*?)(<!-- /xref -->)", re.S)
ENTRY = re.compile(r"^ {2,6}(?:(-[A-Za-z0-9])(?:, |$|(?=\s)))?(--[A-Za-z0-9-]+)?((?:\s?[<\[][^\]>]+[>\]](?:\.\.\.)?)*)(?:\s{2,}(.*))?$")
ARG = re.compile(r"^  ([<\[][^\]>]+[>\]](?:\.\.\.)?)(?:\s{2,}(.*))?$")
COMMAND = re.compile(r"^\$ ((?:sudo )?xref .+)$", re.M)


def parse_help(text):
    """Split clap help into (usage, [(section, [entry])]); entry = {flag, short, value, text, default, env, values}."""
    lines = text.splitlines()
    usage = next((l[len("Usage: "):] for l in lines if l.startswith("Usage: ")), "")
    sections, current = [], None
    for line in lines:
        if line in ("Arguments:", "Options:"):
            current = (line[:-1], [])
            sections.append(current)
            continue
        if line.startswith("Commands:"):
            current = None
        if current is None:
            continue
        indent = len(line) - len(line.lstrip(" "))
        arg = ARG.match(line) if current[0] == "Arguments" else None
        opt = ENTRY.match(line) if current[0] == "Options" and indent <= 6 and line.lstrip().startswith("-") else None
        if arg:
            current[1].append({"flag": arg.group(1), "short": None, "value": "", "text": [arg.group(2) or ""], "values": []})
        elif opt:
            current[1].append({"flag": opt.group(2) or opt.group(1), "short": opt.group(1) if opt.group(2) else None,
                               "value": (opt.group(3) or "").strip(), "text": [opt.group(4) or ""], "values": []})
        elif current[1] and line.strip():
            entry, body = current[1][-1], line.strip()
            if body == "Possible values:":
                entry["in_values"] = True
            elif entry.get("in_values") and body.startswith("- "):
                entry["values"].append(body[2:])
            else:
                entry["text"].append(body)
    for _, entries in sections:
        for entry in entries:
            text = " ".join(t for t in entry.pop("text") if t).strip()
            entry.pop("in_values", None)
            default = re.search(r"\[default: ([^\]]+)\]", text)
            env = re.search(r"\[env: ([^\]]+)\]", text)
            entry["default"] = default.group(1) if default else None
            entry["env"] = env.group(1).rstrip("=") if env else None
            entry["text"] = re.sub(r"\s*\[(default|env): [^\]]+\]", "", text).strip()
    return usage, sections


def options_md(help_text):
    _, sections = parse_help(help_text)
    cell = lambda s: s.replace("|", "\\|")  # noqa: E731
    out = []
    for name, entries in sections:
        entries = [e for e in entries if e["flag"] not in ("--help", "--version")]
        if not entries:
            continue
        out += [f"**{name}**", "", "| Option | Description | Default |", "| --- | --- | --- |"]
        for e in entries:
            flag = (f"`{e['short']}`, " if e["short"] else "") + f"`{e['flag']}" + (f" {e['value']}`" if e["value"] else "`")
            text = e["text"] if not e["text"] or e["text"].endswith(".") else e["text"] + "."
            if e["values"]:
                pairs = [value.partition(":") for value in e["values"]]
                text += " Values: " + "; ".join(f"`{k.strip()}`" + (f" ({d.strip()})" if d else "") for k, _, d in pairs) + "."
            if e["env"]:
                text += f" Environment: `{e['env']}`."
            default = f"`{e['default']}`" if e["default"] else ""
            out.append(f"| {cell(flag)} | {cell(text)} | {cell(default)} |")
        out.append("")
    return "\n".join(out).rstrip() + "\n"


NORMALIZATION = ("Output is unchanged except that whitespace at the end of each line and empty lines at the end "
                 "of the output are removed; long outputs are cut where marked.")


def normalize(text):
    """The only change made to recorded output (stated by NORMALIZATION): strip whitespace at line ends and
    trailing empty lines. Leading whitespace, inner empty lines and every other byte are kept."""
    lines = [line.rstrip() for line in text.split("\n")]
    while lines and not lines[-1]:
        lines.pop()
    return "\n".join(lines)


def run_example(xref, cmd, inputs, limit, start=None, timeout=300, expected=0):
    argv = shlex.split(cmd)
    sudo = argv[0] == "sudo"
    if sudo:
        argv = argv[1:]
    assert argv[0] == "xref", f"examples must start with `xref` or `sudo xref`: {cmd}"
    prefix = ["sudo", "-n"] if sudo else []
    # xref never overwrites an `--out` file: remove the one an earlier recording of this example left.
    if "--out" in argv[:-1]:
        target = Path(inputs) / argv[argv.index("--out") + 1]
        if target.is_file():
            subprocess.run([*prefix, "rm", "-f", "--", str(target)], check=True)
    proc = subprocess.run([*prefix, str(xref), *argv[1:]], cwd=inputs, capture_output=True, text=True, timeout=timeout)
    stdout, stderr = normalize(proc.stdout), normalize(proc.stderr)
    if "File exists (os error 17)" in stderr:
        raise ValueError(f"`{cmd}` found its output file already there; nothing is recorded")
    # A failing example is recorded only when its block says so (`<!-- xref:run exit=1 -->`).
    if proc.returncode != expected:
        raise ValueError(f"`{cmd}` exited with {proc.returncode}, expected {expected}: {stderr[-300:]}")
    # The output is published verbatim: refuse to record a private home directory (run from a neutral DIR instead).
    for private in {str(Path.home()), "/home/", "/Users/"}:
        if private in stdout or private in stderr:
            raise ValueError(f"output of `{cmd}` contains a home-directory path; record from a neutral --inputs DIR")
    sub = argv[3] if len(argv) > 3 and argv[1] == "-b" else (argv[1] if len(argv) > 1 else "")
    lang = "c" if sub in ("c", "decomp") else "asm" if sub == "asm" else "text"
    if "--json" in argv and stdout.startswith("{"):
        lang = "json"
    out = ["```console", f"$ {cmd}", "```", ""]
    lines = stdout.split("\n") if stdout else []
    if lines:
        first = 0
        if start:
            first = next((i for i, line in enumerate(lines) if re.search(start, line)), None)
            if first is None:
                raise ValueError(f"no stdout line matches from={start!r} in: {cmd}")
        shown = lines[first : first + limit]
        if first:
            out.append(f"*First {first} lines omitted; shown from the first line matching `{start}`.*")
            out.append("")
        out += [f"```{lang} output", *shown, "```"]
        if first + len(shown) < len(lines):
            out.append(f"*Output cut here: lines {first + 1}–{first + len(shown)} of {len(lines)} shown.*")
        out.append("")
    else:
        out += ["*(no stdout)*", ""]
    if proc.returncode:
        out += [f"Exit status {proc.returncode}.", ""]
    if stderr:
        out += ["```stderr", stderr, "```", ""]
    return "\n".join(out)


def commands(text):
    """The command of each `xref:run` block of a page, one `$ xref ...` line each: the first such
    line of the block. The recorded output under it may hold lines that look like a command."""
    runs = (COMMAND.search(block.group(4)) for block in BLOCK.finditer(text) if block.group(2) == "run")
    return "\n".join(found.group(0) for found in runs if found)


def provenance(xref, inputs, note, text):
    """Name only the input binaries the commands in `text` pass with `-b` or `--other`, or as the
    two paths of `changes`. `text` is what `commands` returns for the page."""
    version = subprocess.run([str(xref), "-V"], capture_output=True, text=True).stdout.strip()
    named = set(re.findall(r"^\$ (?:sudo )?xref .*?(?:-b|--other) (\S+)", text, re.M))
    named |= set(re.findall(r"^\$ (?:sudo )?xref .*--other (\S+)", text, re.M))
    # `changes` takes its two builds as paths and no `-b`. Examples run in the inputs directory, so
    # NAME, `./NAME` and the absolute path of NAME in that directory are all the input NAME. A file
    # of that name in another directory is not. An input may be a link to a file elsewhere, so
    # only the directory of the path is resolved.
    home = inputs.resolve()
    for line in re.findall(r"^\$ (?:sudo )?xref changes (.+)$", text, re.M):
        for word in shlex.split(line):
            path = home / word
            if path.name in INPUTS and path.parent.resolve() == home:
                named.add(path.name)
    used = [desc for name, desc in INPUTS.items() if name in named and (inputs / name).exists()]
    out = f"Recorded with {note or version} on Linux x86-64"
    if used:
        out += ", on " + "; ".join(used)
    if re.search(r"^\$ (?:sudo )?xref .*--pid \d+", text, re.M):
        out += (". Live examples ran against one ripgrep process filtering an endless input stream;"
                " commands shown with `sudo` ran as root")
    return f"{out}. {NORMALIZATION}\n"


def refresh(page, xref, inputs, note, pid=None):
    text = page.read_text(encoding="utf-8")
    helps = {}

    def help_of(command):
        if command not in helps:
            helps[command] = subprocess.run([str(xref), *command.split(), "--help"], capture_output=True, text=True).stdout
        return helps[command]

    def fill(m):
        kind, arg = m.group(2), m.group(3).strip()
        if kind == "usage":
            usage, _ = parse_help(help_of(arg))
            usage = re.sub(r"^\S+", "xref", usage)
            body = f"```text\n{usage}\n```\n"
        elif kind == "options":
            body = options_md(help_of(arg))
        elif kind == "run":
            cmd = COMMAND.search(m.group(4))
            if not cmd:
                raise ValueError(f"{page.name}: xref:run block without a `$ xref ...` command")
            limit = int(re.search(r"max=(\d+)", arg).group(1)) if "max=" in arg else 40
            start = re.search(r'from="([^"]+)"', arg)
            expected = int(re.search(r"exit=(\d+)", arg).group(1)) if "exit=" in arg else 0
            # Live examples keep `--pid N` in the page; it is replaced by the PID of the current target run.
            # Offline examples (`profile import`, `edges import`) name the PID inside their recorded input.
            live = re.search(r"\blive \w", cmd.group(1))
            line = re.sub(r"--pid \d+", f"--pid {pid}", cmd.group(1)) if pid and live else cmd.group(1)
            body = run_example(xref, line, inputs, limit, start.group(1) if start else None, expected=expected)
            print(f"{page.name}: {line}", file=sys.stderr)
        else:
            body = provenance(xref, inputs, note, commands(text))
        return m.group(1) + body + m.group(5)

    page.write_text(BLOCK.sub(fill, text), encoding="utf-8")


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--xref", required=True, help="xref binary to record with (its file name should be `xref`)")
    ap.add_argument("--inputs", required=True, help="directory holding the public input binaries")
    ap.add_argument("--note", default="", help="extra provenance note, e.g. the source commit")
    ap.add_argument("--pid", type=int, help="PID of the running live target; replaces `--pid N` in live examples")
    ap.add_argument("pages", nargs="*", help="pages to refresh (default: every docs/cli/*.md)")
    args = ap.parse_args()
    xref, inputs = Path(args.xref).resolve(), Path(args.inputs).resolve()
    for page in [Path(p) for p in args.pages] or sorted(CLI.glob("*.md")):
        refresh(page, xref, inputs, args.note, args.pid)


if __name__ == "__main__":
    main()
