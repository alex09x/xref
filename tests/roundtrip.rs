/*
 * XRef — listings compute what the functions compute (#539 to #547)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! tests/fixtures/native/mixed.c: 150 functions that mix the widths and the signs of integers, made by
//! scripts/roundtrip.py. The C compiler of the host compiles their listings, and both sides run with the same
//! arguments.

#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::{collections::BTreeMap, error::Error, fmt::Write as _, path::Path, process::Command};

const COUNT: usize = 150;

fn output(command: &mut Command) -> Result<String, Box<dyn Error>> {
    let output = command.output()?;
    assert!(output.status.success(), "{command:?}: {}", String::from_utf8_lossy(&output.stderr));
    Ok(String::from_utf8(output.stdout)?)
}

/// The listings of the functions `f0`, `f1` and so on, by their numbers.
fn listings(binary: &Path) -> Result<BTreeMap<usize, String>, Box<dyn Error>> {
    let xref = |args: &[&str]| output(Command::new(env!("CARGO_BIN_EXE_xref")).arg("-b").arg(binary).args(args));
    let symbols = xref(&["sym", ""])?;
    let number = |name: &str| name.strip_prefix('f').and_then(|number| number.parse::<usize>().ok());
    let mut places = BTreeMap::new();
    for line in symbols.lines() {
        let mut words = line.split_whitespace();
        if let (Some(at), Some(number)) = (words.next(), words.next().and_then(number)) {
            places.insert(number, at);
        }
    }
    let args: Vec<&str> = std::iter::once("c").chain(places.values().copied()).collect();
    let text = xref(&args)?;
    let functions = text.split("/*\n * f").skip(1).filter_map(|listing| {
        let (number, _) = listing.split_once(' ')?;
        Some((number.parse().ok()?, listing.split_once("\n */\n")?.1.trim().to_owned()))
    });
    Ok(functions.collect())
}

/// `listing` as `x_N`, and `w_N` that calls it with two arguments.
fn wrapped(number: usize, listing: &str) -> String {
    let (head, body) = listing.split_once('{').expect("no body");
    let head = head.replace(&format!(" f{number}("), &format!(" x_{number}("));
    // `int f()` and `u64 f()` with a value of 32 bits are the same code.
    let low = match head.split(' ').next() {
        Some(ty @ ("i8" | "i16" | "i32")) => format!("(u{})", &ty[1..]),
        _ => String::new(),
    };
    let names = head.split(['(', ',', ')']).skip(1).filter_map(|parameter| parameter.trim().rsplit(' ').next());
    let given: Vec<&str> = names
        .filter(|name| name.starts_with("arg_"))
        .map(|name| match name {
            "arg_0" => "a",
            "arg_1" => "b",
            _ => "0",
        })
        .collect();
    let call = format!("{low}x_{number}({})", given.join(", "));
    format!("static {head}{{{body}\nstatic u64 w_{number}(u64 a, u64 b) {{ return (u64){call}; }}\n")
}

/// Runs the functions and their listings, and gives the lines of those that differ.
fn differences(binary: &str) -> Result<String, Box<dyn Error>> {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/native");
    let listings = listings(&fixtures.join(binary))?;
    assert_eq!(listings.len(), COUNT);
    let (mut code, mut calls) = ("#include \"roundtrip.h\"\n".to_owned(), String::new());
    for (&number, listing) in &listings {
        write!(code, "u64 f{number}(u64, u64);\n{}", wrapped(number, listing))?;
        writeln!(calls, "  compare({number}, f{number}, w_{number});")?;
    }
    writeln!(code, "int main(void) {{\n{calls}  return 0;\n}}")?;
    let folder = std::env::temp_dir().join(format!("xref-roundtrip-{binary}-{}", std::process::id()));
    std::fs::create_dir_all(&folder)?;
    let (source, program) = (folder.join("listings.c"), folder.join("compare"));
    std::fs::write(&source, code)?;
    // Sums wrap in the source of the fixture and in the processor.
    let mut compiler = Command::new("cc");
    compiler.args(["-O1", "-w", "-fwrapv", "-fno-strict-aliasing", "-I"]).arg(&fixtures);
    output(compiler.arg(&source).arg(fixtures.join("mixed.c")).arg("-o").arg(&program))?;
    let found = output(&mut Command::new(&program))?;
    std::fs::remove_dir_all(&folder)?;
    Ok(found)
}

#[test]
fn x86_64_listings_compute_what_the_functions_compute() -> Result<(), Box<dyn Error>> {
    assert_eq!(differences("mixed.x86_64.elf")?, "");
    Ok(())
}

#[test]
fn arm64_listings_compute_what_the_functions_compute() -> Result<(), Box<dyn Error>> {
    assert_eq!(differences("mixed.aarch64.elf")?, "");
    Ok(())
}

#[test]
fn listings_of_code_that_is_not_optimised_compute_the_same() -> Result<(), Box<dyn Error>> {
    for arch in ["x86_64", "aarch64"] {
        assert_eq!(differences(&format!("mixed0.{arch}.elf"))?, "", "{arch}");
    }
    Ok(())
}
