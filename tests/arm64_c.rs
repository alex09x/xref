/*
 * XRef — `c` and `card` on arm64 code: declared variables, typed parameters, no registers
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

type Error = Box<dyn std::error::Error>;

const BUILDS: [&str; 2] = ["same.aarch64.elf", "same.arm64.macho"];

const FUNCTIONS: [&str; 12] = [
    "same_target",
    "same_caller_a",
    "same_caller_b",
    "same_seed",
    "same_index",
    "same_checked",
    "same_dispatch",
    "same_fields",
    "same_magic",
    "same_limit",
    "same_scale",
    "same_inline",
];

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

/// The fixture's functions by name (without the `_` Mach-O puts before C names).
fn addresses(file: &Path) -> Result<BTreeMap<String, String>, Error> {
    let mut found = BTreeMap::new();
    for line in xref(file, &["sym", ""])?.lines() {
        let Some((address, name)) = line.split_once("  ") else { continue };
        let name = name.strip_prefix('_').unwrap_or(name);
        let name = if name.contains("same_all") { "same_all" } else { name };
        found.insert(name.to_owned(), address.to_owned());
    }
    Ok(found)
}

/// The identifiers of a statement line, outside strings and comments.
fn identifiers(line: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut code = String::new();
    let (mut quoted, mut comment, mut escaped) = (false, false, false);
    let chars: Vec<char> = line.chars().collect();
    let mut at = 0;
    while at < chars.len() {
        let c = chars[at];
        if comment {
            if c == '*' && chars.get(at + 1) == Some(&'/') {
                comment = false;
                at += 1;
            }
        } else if quoted {
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                quoted = false;
            }
        } else if c == '"' {
            quoted = true;
        } else if c == '/' && chars.get(at + 1) == Some(&'*') {
            comment = true;
        } else {
            code.push(c);
            at += 1;
            continue;
        }
        code.push(' ');
        at += 1;
    }
    let mut word = String::new();
    for c in code.chars().chain([' ']) {
        if c.is_ascii_alphanumeric() || c == '_' {
            word.push(c);
        } else if !word.is_empty() {
            if !word.starts_with(|c: char| c.is_ascii_digit()) {
                words.push(word.clone());
            }
            word.clear();
        }
    }
    words
}

/// A register name: `x8`, `w0`.
fn is_register(word: &str) -> bool {
    let mut chars = word.chars();
    matches!(chars.next(), Some('x' | 'w')) && !word[1..].is_empty() && word[1..].chars().all(|c| c.is_ascii_digit())
}

/// The lines between the signature and the closing brace.
fn body(text: &str) -> Vec<&str> {
    text.lines().skip_while(|line| !line.ends_with(") {")).skip(1).filter(|line| *line != "}").collect()
}

#[test]
fn c_declares_variables_and_names_no_registers() -> Result<(), Error> {
    for build in BUILDS {
        let file = input(build);
        let addresses = addresses(&file)?;
        for function in FUNCTIONS.iter().chain(&["same_all"]) {
            let at = addresses.get(*function).ok_or_else(|| format!("{build}: no symbol {function}"))?;
            let text = xref(&file, &["c", at])?;
            for line in body(&text) {
                let registers: Vec<String> = identifiers(line).into_iter().filter(|word| is_register(word)).collect();
                assert!(registers.is_empty(), "{build} {function}: {registers:?} in {line:?}\n{text}");
            }
        }
        let all = xref(&file, &["c", &addresses["same_all"]])?;
        let declared = body(&all).into_iter().any(|line| {
            let words = identifiers(line);
            line.ends_with(';')
                && !line.contains('=')
                && words.last().is_some_and(|name| ["v_", "ptr_", "slot_"].iter().any(|stem| name.starts_with(stem)))
        });
        assert!(declared, "{build}: no declaration\n{all}");
    }
    Ok(())
}

#[test]
fn c_prints_the_parameters_the_source_declares() -> Result<(), Error> {
    let expected = [
        ("same_target", " *   params: arg_0 (x0): u64", "same_target(u64 arg_0) {"),
        ("same_index", " *   params: arg_0 (x0): ptr, arg_1 (x1): u64", "(const void *arg_0, u64 arg_1) {"),
        ("same_fields", " *   params: arg_0 (x0): ptr", "(const void *arg_0) {"),
        ("same_checked", " *   params: arg_0 (w0): u32", "(u32 arg_0) {"),
        ("same_scale", " *   params: arg_0 (d0): f64", "(f64 arg_0) {"),
        ("same_inline", " *   params: arg_0 (x0): ptr", "(const void *arg_0) {"),
    ];
    for build in BUILDS {
        let file = input(build);
        let addresses = addresses(&file)?;
        for (function, header, signature) in expected {
            let text = xref(&file, &["c", &addresses[function]])?;
            assert!(text.lines().any(|line| line == header), "{build} {function}: {header}\n{text}");
            assert!(text.lines().any(|line| line.ends_with(signature)), "{build} {function}: {signature}\n{text}");
        }
        let seed = xref(&file, &["c", &addresses["same_seed"]])?;
        assert!(!seed.contains("params:") && seed.contains("same_seed() {"), "{build}\n{seed}");
    }
    Ok(())
}

#[test]
fn card_reports_the_parameters_as_inputs() -> Result<(), Error> {
    let expected: [(&str, &[&str]); 5] = [
        ("same_target", &["x0"]),
        ("same_index", &["x0", "x1"]),
        ("same_dispatch", &["x0", "x1"]),
        ("same_scale", &["d0"]),
        ("same_seed", &[]),
    ];
    for build in BUILDS {
        let file = input(build);
        let addresses = addresses(&file)?;
        for (function, registers) in expected {
            let card: Value = serde_json::from_str(&xref(&file, &["card", &addresses[function], "--json"])?)?;
            let inputs: Vec<&str> =
                card["inputs"]["registers"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
            assert_eq!(inputs, registers, "{build} {function}: {card}");
        }
    }
    Ok(())
}
