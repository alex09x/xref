/*
 * XRef — imm, disp, const, istr and table give the same answers on x86-64 and arm64
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! tests/fixtures/arm64/same.rs built for x86-64 Linux, aarch64 Linux and arm64 macOS
//! (generate.py): the functions each search names must be the same on every build (#347).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;

type Error = Box<dyn std::error::Error>;

const BUILDS: [&str; 3] = ["same.x86_64.elf", "same.aarch64.elf", "same.arm64.macho"];

fn input(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/arm64").join(name)
}

fn run(file: &Path, args: &[&str]) -> Result<std::process::Output, Error> {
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

/// The fixture's functions by address, without the `_` Mach-O puts before C names.
fn names(file: &Path) -> Result<BTreeMap<u64, String>, Error> {
    let mut found = BTreeMap::new();
    for line in xref(file, &["sym", ""])?.lines() {
        let Some((address, name)) = line.split_once("  ") else { continue };
        let (Some(address), name) = (hex(address), name.strip_prefix('_').unwrap_or(name)) else { continue };
        found.insert(address, name.to_owned());
    }
    Ok(found)
}

fn address(names: &BTreeMap<u64, String>, wanted: &str) -> Result<String, Error> {
    let found = names.iter().find(|(_, name)| *name == wanted).ok_or_else(|| format!("no symbol {wanted}"))?;
    Ok(format!("{:#x}", found.0))
}

/// The functions named after `in` on the lines of the output (`0x…` or `0x…..0x…`).
fn functions_in(text: &str, names: &BTreeMap<u64, String>) -> String {
    let start = |line: &str| {
        let after = line.split("  in ").nth(1)?.split_whitespace().next()?;
        hex(after.split("..").next()?)
    };
    let found: BTreeSet<String> = text
        .lines()
        .filter_map(start)
        .map(|at| names.get(&at).cloned().unwrap_or_else(|| format!("{at:#x}")))
        .collect();
    format!("{found:?}")
}

/// Every answer on one build, with addresses replaced by names.
fn answers(file: &Path) -> Result<BTreeMap<&'static str, String>, Error> {
    let names = names(file)?;
    let at = |name| address(&names, name);
    let mut out = BTreeMap::new();
    let mut ask = |key, args: &[&str]| -> Result<(), Error> {
        out.insert(key, functions_in(&xref(file, args)?, &names));
        Ok(())
    };
    ask("imm", &["imm", "0x123456789abcdef0"])?;
    ask("imm --cmp", &["imm", "1000", "--cmp", "--in", &at("same_limit")?])?;
    ask("imm --store", &["imm", "0x2a", "--store"])?;
    ask("disp", &["disp", "0x48", "--in", &at("same_fields")?])?;
    ask("disp --write", &["disp", "0x48", "0x4c", "--write", "--in", &at("same_fields")?])?;
    ask("const", &["const", "--f64", "1.37"])?;
    ask("istr", &["istr", "XREF_INLINE_TEXT"])?;
    // TABLE starts with the slot holding `same_caller_a`, which `callers` names.
    let callers = xref(file, &["callers", &at("same_caller_a")?])?;
    let slot = (callers.lines())
        .find_map(|line| line.strip_prefix("slot ")?.split_whitespace().next())
        .ok_or("no slot holds same_caller_a")?;
    let table = xref(file, &["table", slot, "--stride", "16"])?;
    let filled: Vec<String> = (table.lines())
        .filter_map(|line| line.split("-> ").nth(1)?.split_whitespace().next().and_then(hex))
        .map(|target| names.get(&target).cloned().unwrap_or_else(|| format!("{target:#x}")))
        .collect();
    out.insert("table", format!("{filled:?}"));
    Ok(out)
}

#[test]
fn searches_answer_the_same_on_x86_64_and_arm64() -> Result<(), Error> {
    let x86 = answers(&input(BUILDS[0]))?;
    assert_eq!(x86["imm"], r#"{"same_magic"}"#);
    assert_eq!(x86["imm --cmp"], r#"{"same_limit"}"#);
    assert_eq!(x86["imm --store"], r#"{"same_fields"}"#);
    assert_eq!(x86["disp"], r#"{"same_fields"}"#);
    assert_eq!(x86["disp --write"], r#"{"same_fields"}"#);
    assert_eq!(x86["const"], r#"{"same_scale"}"#);
    assert_eq!(x86["istr"], r#"{"same_inline"}"#);
    assert_eq!(x86["table"], r#"["same_caller_a", "same_caller_b"]"#);
    for build in &BUILDS[1..] {
        assert_eq!(answers(&input(build))?, x86, "{build}");
    }
    Ok(())
}

#[test]
fn a_movk_sequence_is_one_immediate_and_x86_64_only_options_are_refused() -> Result<(), Error> {
    for build in &BUILDS[1..] {
        let file = input(build);
        let names = names(&file)?;
        let magic = xref(&file, &["imm", "0x123456789abcdef0", "--in", &address(&names, "same_magic")?])?;
        assert!(magic.contains("movk x8, #0x1234, lsl #48") && magic.ends_with("1 hits\n"), "{build}: {magic}");
        // The halves of the sequence are no values of their own.
        let half = xref(&file, &["imm", "0xdef0", "--in", &address(&names, "same_magic")?])?;
        assert!(half.ends_with("0 hits\n"), "{build}: {half}");
        let compared = xref(&file, &["imm", "0x123456789abcdef0", "--cmp"])?;
        assert!(compared.contains("cmp x0, x8"), "{build}: {compared}");
        for refused in [&["disp", "0x48", "--who-serializes"][..], &["disp", "0x48", "--stack"]] {
            let out = run(&file, refused)?;
            assert!(!out.status.success(), "{build}: {refused:?}");
            assert!(String::from_utf8_lossy(&out.stderr).contains("x86-64 code only"), "{build}: {refused:?}");
        }
    }
    Ok(())
}
