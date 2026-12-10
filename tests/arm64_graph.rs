/*
 * XRef — path, tree, dump, diff-c and callargs on arm64 give the x86-64 build's answers
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! #347: the call graph (`path`, `tree`), the pseudo-C texts (`dump`, `diff-c`) and the constant
//! call arguments (`callargs`) of tests/fixtures/arm64/same.rs, built for x86-64 Linux, aarch64
//! Linux and arm64 macOS. Addresses differ between the builds; the functions named must not.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

type Error = Box<dyn std::error::Error>;

const BUILDS: [&str; 3] = ["same.x86_64.elf", "same.aarch64.elf", "same.arm64.macho"];

fn input(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/arm64").join(name)
}

fn run(file: &Path, args: &[&str]) -> Result<Output, Error> {
    Ok(Command::new(env!("CARGO_BIN_EXE_xref")).arg("-b").arg(file).args(args).output()?)
}

fn xref(file: &Path, args: &[&str]) -> Result<String, Error> {
    let out = run(file, args)?;
    if !out.status.success() {
        return Err(format!("xref {args:?}: {}", String::from_utf8_lossy(&out.stderr)).into());
    }
    Ok(String::from_utf8(out.stdout)?)
}

fn hex(text: &str) -> Option<u64> {
    u64::from_str_radix(text.strip_prefix("0x")?, 16).ok()
}

/// The fixture's functions by address, without the Mach-O `_` prefix; the entry point is `entry`.
fn names(file: &Path) -> Result<BTreeMap<u64, String>, Error> {
    let mut found = BTreeMap::new();
    for line in xref(file, &["sym", ""])?.lines() {
        let Some((address, name)) = line.split_once("  ") else { continue };
        let (Some(address), name) = (hex(address), name.strip_prefix('_').unwrap_or(name)) else { continue };
        let name = match name {
            "start" | "main" => "entry",
            name if name.contains("same_all") => "same_all",
            name => name,
        };
        found.insert(address, name.to_owned());
    }
    Ok(found)
}

fn at(names: &BTreeMap<u64, String>, wanted: &str) -> Result<String, Error> {
    let found = names.iter().find(|(_, name)| *name == wanted).ok_or_else(|| format!("no symbol {wanted}"))?;
    Ok(format!("{:#x}", found.0))
}

fn name(names: &BTreeMap<u64, String>, word: &str) -> String {
    let address = word.split("..").next().unwrap_or(word);
    hex(address).and_then(|address| names.get(&address).cloned()).unwrap_or_else(|| word.to_owned())
}

/// The answers of `path`, `tree` and `callargs`, with addresses replaced by function names.
fn answers(file: &Path) -> Result<BTreeMap<&'static str, String>, Error> {
    let names = names(file)?;
    let mut out = BTreeMap::new();
    let path = xref(file, &["path", &at(&names, "entry")?, &at(&names, "same_target")?])?;
    let chains: BTreeSet<String> = (path.lines().filter(|line| line.contains(" -> ")))
        .map(|line| {
            let nodes = line.split("  (via").next().unwrap_or(line);
            nodes.split(" -> ").map(|node| name(&names, node.split_whitespace().next().unwrap_or(node))).collect()
        })
        .map(|nodes: Vec<String>| nodes.join(" -> "))
        .collect();
    out.insert("path", format!("{chains:?}"));
    for (key, root, callers) in [("tree", "same_all", None), ("tree --callers", "same_target", Some("--callers"))] {
        let root = at(&names, root)?;
        let mut args = vec!["tree", root.as_str(), "--depth", "1"];
        args.extend(callers);
        let tree = xref(file, &args)?;
        let nodes: BTreeSet<String> = (tree.lines().skip(1))
            .filter_map(|line| line.split_whitespace().next().map(|word| name(&names, word)))
            .collect();
        out.insert(key, format!("{nodes:?}"));
    }
    // A literal argument of the fixture's own functions (`same_dispatch(black_box(1), 5)`).
    out.insert("callargs", callargs(file, &names, "5")?);
    Ok(out)
}

/// The fixture functions `callargs VALUE` names in an argument register, with how many of their
/// call sites pass it. The x86-64 scanner also reads a `mov [rsp], imm` before a call as a stack
/// argument (`stack0`), which is how `black_box(5)` spills its value; the arm64 lifter reads that
/// slot as a local, so stack arguments are left out of the comparison.
fn callargs(file: &Path, names: &BTreeMap<u64, String>, value: &str) -> Result<String, Error> {
    let callargs = xref(file, &["callargs", value])?;
    let groups: BTreeSet<String> = (callargs.lines().filter_map(|line| line.strip_prefix("callee ")))
        .filter(|line| {
            let argument = line.split_once(": ").and_then(|(head, _)| head.split_whitespace().last());
            !argument.is_some_and(|argument| argument.starts_with("stack"))
        })
        .map(|line| {
            let callee = name(names, line.split_whitespace().next().unwrap_or(""));
            let counts = line.split_once(": ").map_or("", |(_, rest)| rest.split(" call sites").next().unwrap_or(""));
            format!("{callee} {counts}")
        })
        .filter(|group| group.starts_with("same_"))
        .collect();
    Ok(format!("{groups:?}"))
}

#[test]
fn path_tree_and_callargs_answer_on_arm64_like_the_x86_64_build() -> Result<(), Error> {
    let x86 = answers(&input(BUILDS[0]))?;
    assert!(x86["path"].contains("entry -> same_all -> same_caller_a -> same_target"), "{}", x86["path"]);
    assert!(x86["tree"].contains("same_caller_b") && x86["tree"].contains("same_seed"), "{}", x86["tree"]);
    assert_eq!(x86["tree --callers"], r#"{"same_caller_a", "same_caller_b"}"#);
    assert_eq!(x86["callargs"], r#"{"same_dispatch 1 of 1"}"#);
    for build in &BUILDS[1..] {
        assert_eq!(answers(&input(build))?, x86, "{build}");
    }
    Ok(())
}

/// The lifter also follows a constant through the stack (`black_box(1)`), which the x86-64
/// scanner of straight-line runs does not: every call site x86-64 names, arm64 names too.
#[test]
fn callargs_on_arm64_names_the_argument_register() -> Result<(), Error> {
    let x86 = input(BUILDS[0]);
    let x86_groups = callargs(&x86, &names(&x86)?, "1")?;
    assert!(x86_groups.contains("same_caller_a 1 of 1"), "{x86_groups}");
    for build in &BUILDS[1..] {
        let file = input(build);
        let groups = callargs(&file, &names(&file)?, "1")?;
        assert!(groups.contains("same_caller_a 1 of 1"), "{build}: {groups}");
        let listed = xref(&file, &["callargs", "1"])?;
        assert!(listed.contains("  x0: 1 of 1 call sites pass 0x1") && listed.contains("x0=0x1"), "{listed}");
    }
    Ok(())
}

#[test]
fn dump_writes_the_arm64_pseudo_c_of_every_function() -> Result<(), Error> {
    for build in &BUILDS[1..] {
        let dir = std::env::temp_dir().join(format!("xref-arm64-dump-{}-{build}", std::process::id()));
        let report = xref(&input(build), &["dump", "--out", dir.to_str().ok_or("non-utf8 temp dir")?])?;
        assert!(report.starts_with("dumped "), "{build}: {report}");
        let mut all = String::new();
        let mut pending = vec![dir.clone()];
        while let Some(at) = pending.pop() {
            for entry in std::fs::read_dir(&at)? {
                let path = entry?.path();
                if path.is_dir() {
                    pending.push(path);
                } else {
                    all.push_str(&std::fs::read_to_string(&path)?);
                }
            }
        }
        std::fs::remove_dir_all(&dir)?;
        assert!(all.contains("same_target(arg_0 ^ 3) + 2;") && all.contains("arm64, AAPCS64"), "{build}: {all}");
    }
    Ok(())
}

#[test]
fn diff_c_compares_arm64_pseudo_c_and_refuses_another_architecture() -> Result<(), Error> {
    let (x86, elf, macho) = (input(BUILDS[0]), input(BUILDS[1]), input(BUILDS[2]));
    for file in [&elf, &macho] {
        let names = names(file)?;
        let diff = xref(file, &["diff-c", &at(&names, "same_caller_a")?, &at(&names, "same_caller_b")?])?;
        assert!(diff.starts_with("=== diff ") && diff.contains("\n- ") && diff.contains("\n+ "), "{diff}");
        assert!(diff.contains("^ 3"), "{diff}");
    }
    // A second arm64 binary: the function against itself there.
    for file in [&elf, &macho] {
        let caller = at(&names(file)?, "same_caller_b")?;
        let other = file.to_str().ok_or("non-utf8 fixture path")?;
        let same = xref(file, &["diff-c", &caller, "--other", other, "--target", &caller])?;
        assert!(same.contains("identical normalized pseudo-C"), "{same}");
    }
    let elf_names = names(&elf)?;
    let x86_path = x86.to_str().ok_or("non-utf8 fixture path")?;
    let refused = run(&elf, &["diff-c", &at(&elf_names, "same_caller_b")?, "--other", x86_path, "--target", "0x0"])?;
    let stderr = String::from_utf8_lossy(&refused.stderr);
    assert!(!refused.status.success() && stderr.contains("one architecture"), "{stderr}");
    Ok(())
}
