/*
 * XRef — card, slice, match, twins and the API card and slice on arm64 code
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! #347: the analyses built on the AAPCS64 lifter and on arm64 signatures give, on the aarch64
//! ELF and arm64 Mach-O builds of tests/fixtures/arm64/same.rs, the answers the x86-64 build
//! gives: the same callees, the same slice target, and `match` pairs the functions of the same
//! name across the architectures.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{Value, json};

type Error = Box<dyn std::error::Error>;

const BUILDS: [&str; 3] = ["same.x86_64.elf", "same.aarch64.elf", "same.arm64.macho"];

fn input(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/arm64").join(name)
}

fn xref(file: &Path, args: &[&str]) -> Result<String, Error> {
    let out = Command::new(env!("CARGO_BIN_EXE_xref")).arg("-b").arg(file).args(args).output()?;
    if !out.status.success() {
        return Err(format!("xref {args:?}: {}", String::from_utf8_lossy(&out.stderr)).into());
    }
    Ok(String::from_utf8(out.stdout)?)
}

fn query(file: &Path, request: &Value) -> Result<Value, Error> {
    let out =
        Command::new(env!("CARGO_BIN_EXE_xref")).arg("-b").arg(file).arg("query").arg(request.to_string()).output()?;
    Ok(serde_json::from_slice(&out.stdout)?)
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
        let name = if name.contains("same_all") { "same_all" } else { name };
        found.insert(address, name.to_owned());
    }
    Ok(found)
}

fn address(names: &BTreeMap<u64, String>, wanted: &str) -> Result<String, Error> {
    let found = names.iter().find(|(_, name)| *name == wanted).ok_or_else(|| format!("no symbol {wanted}"))?;
    Ok(format!("{:#x}", found.0))
}

/// The names of the functions a card lists as callees, and how many inputs and panics it has.
fn card(file: &Path, names: &BTreeMap<u64, String>, function: &str) -> Result<(BTreeSet<String>, usize, bool), Error> {
    let card: Value = serde_json::from_str(&xref(file, &["card", &address(names, function)?, "--json"])?)?;
    let callees = (card["callees"].as_array().into_iter().flatten())
        .filter_map(|call| names.get(&call["target"].as_u64()?).cloned())
        .collect();
    let inputs = card["inputs"]["registers"].as_array().map_or(0, Vec::len);
    let panics = card["panic_callees"].as_array().is_some_and(|rows| !rows.is_empty());
    Ok((callees, inputs, panics))
}

#[test]
fn card_lists_the_callees_inputs_and_panics_the_x86_64_build_lists() -> Result<(), Error> {
    let mut answers = Vec::new();
    for build in BUILDS {
        let file = input(build);
        let names = names(&file)?;
        let all = card(&file, &names, "same_all")?;
        let caller = card(&file, &names, "same_caller_b")?;
        let checked = card(&file, &names, "same_checked")?;
        answers.push((build, all.0, caller, checked.2));
    }
    let x86 = answers[0].clone();
    assert!(x86.1.contains("same_caller_a") && x86.1.contains("same_checked"), "{:?}", x86.1);
    assert_eq!(x86.2.0, BTreeSet::from(["same_target".to_owned()]));
    for answer in &answers[1..] {
        assert_eq!((&answer.1, &answer.2, answer.3), (&x86.1, &x86.2, x86.3), "{}", answer.0);
    }
    // The arm64 call arguments come from the lifter.
    let file = input(BUILDS[1]);
    let text = xref(&file, &["card", &address(&names(&file)?, "same_caller_b")?])?;
    assert!(text.contains("same_target(arg_0 ^ 3)") && text.contains("registers: x0"), "{text}");
    Ok(())
}

#[test]
fn slice_keeps_the_statements_reaching_a_call() -> Result<(), Error> {
    for build in BUILDS {
        let file = input(build);
        let names = names(&file)?;
        let at = address(&names, "same_caller_b")?;
        let slice = xref(&file, &["slice", &at, "--to", "same_target"])?;
        assert!(slice.starts_with("/* slice of ") && slice.contains("same_target("), "{build}: {slice}");
        let api = query(&file, &json!({"operation": "slice", "address": at, "to": "same_target"}))?;
        assert_eq!(api["data"]["format"], "slice", "{build}: {api}");
        let card = query(&file, &json!({"operation": "card", "address": at}))?;
        assert!(card["data"]["card"].is_object(), "{build}: {card}");
    }
    let file = input(BUILDS[1]);
    let missing = Command::new(env!("CARGO_BIN_EXE_xref"))
        .arg("-b")
        .arg(&file)
        .args(["slice", &address(&names(&file)?, "same_caller_b")?, "--to", "no_such_callee"])
        .output()?;
    assert!(String::from_utf8_lossy(&missing.stderr).contains("not found"), "{missing:?}");
    Ok(())
}

/// The function `match` selects for each query, by name.
fn matched(query: &Path, other: &Path, functions: &[&str]) -> Result<Vec<String>, Error> {
    let (ours, theirs) = (names(query)?, names(other)?);
    let other_path = other.to_str().ok_or("non-utf8 fixture path")?;
    let mut args = vec!["match".to_owned(), "--other".to_owned(), other_path.to_owned(), "--json".to_owned()];
    for function in functions {
        args.push(address(&ours, function)?);
    }
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let report: Value = serde_json::from_str(&xref(query, &args)?)?;
    let best = |report: &Value| {
        let start = report["candidates"][0]["range"]["start"].as_str().and_then(hex)?;
        theirs.get(&start).cloned()
    };
    let reports = report["reports"].as_array().ok_or("no reports")?;
    Ok(reports.iter().map(|report| best(report).unwrap_or_else(|| format!("{report}"))).collect())
}

#[test]
fn match_pairs_the_same_functions_across_x86_64_and_arm64() -> Result<(), Error> {
    for build in &BUILDS[1..] {
        // A Rust string literal has no terminator: the text at its address runs on into the next
        // literal, which the Mach-O linker places differently from the ELF ones. `same_seed`,
        // known by its string only, pairs between the ELF builds.
        let functions: &[&str] = if build.ends_with("elf") {
            &["same_index", "same_checked", "same_seed"]
        } else {
            &["same_index", "same_checked"]
        };
        let expected: Vec<String> = functions.iter().map(|&name| name.to_owned()).collect();
        let (x86, arm) = (input(BUILDS[0]), input(build));
        assert_eq!(matched(&arm, &x86, functions)?, expected, "{build} against x86-64");
        assert_eq!(matched(&x86, &arm, functions)?, expected, "x86-64 against {build}");
    }
    let diff = Command::new(env!("CARGO_BIN_EXE_xref"))
        .arg("-b")
        .arg(input(BUILDS[1]))
        .args(["match", "--diff", "--other", input(BUILDS[0]).to_str().ok_or("path")?, "same_index"])
        .output()?;
    assert!(String::from_utf8_lossy(&diff.stderr).contains("x86-64 code only"), "{diff:?}");
    Ok(())
}

#[test]
fn twins_reads_arm64_signatures() -> Result<(), Error> {
    for build in BUILDS {
        let file = input(build);
        let names = names(&file)?;
        let report: Value =
            serde_json::from_str(&xref(&file, &["twins", &address(&names, "same_checked")?, "--json"])?)?;
        assert!(report["query"]["locations"].as_u64().is_some_and(|n| n > 0), "{build}: {report}");
        assert!(report["query"]["instructions"].as_u64().is_some_and(|n| n > 0), "{build}: {report}");
    }
    Ok(())
}
