/*
 * XRef — `c` of a C# iterator's MoveNext reads as the iterator, with yield return (#399)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::{
    error::Error,
    path::{Path, PathBuf},
    process::Command,
};

/// `tests/fixtures/dotnet/NAME`; `build_iterators.sh` builds Iterators.dll from Iterators.cs.
fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/dotnet").join(name)
}

/// `xref -b BINARY ARGS`.
fn run(binary: &Path, args: &[&str]) -> Result<String, Box<dyn Error>> {
    let output = Command::new(env!("CARGO_BIN_EXE_xref")).arg("-b").arg(binary).args(args).output()?;
    assert!(output.status.success(), "{args:?}: {}", String::from_utf8_lossy(&output.stderr));
    Ok(String::from_utf8(output.stdout)?)
}

/// `c` of the `MoveNext` of the state machine class `<NAME>d__N`, found with `sym`.
fn move_next(binary: &Path, name: &str) -> Result<String, Box<dyn Error>> {
    let sym = run(binary, &["sym", &format!("<{name}>d__")])?;
    let line = sym.lines().find(|line| line.starts_with("0x") && line.contains("::MoveNext")).unwrap_or_default();
    let address = line.split_whitespace().next().unwrap_or_default();
    assert!(!address.is_empty(), "no MoveNext of {name}: {sym}");
    run(binary, &["c", address])
}

/// The output of an iterator the rewrite reads: each value yielded, and no state machine left.
fn assert_iterator(text: &str, yields: &[&str]) {
    for value in yields {
        assert!(text.contains(&format!("yield return {value};")), "yield return {value}: {text}");
    }
    for machine in ["<>1__state", "<>2__current", "goto"] {
        assert!(!text.contains(machine), "{machine}: {text}");
    }
    assert!(text.contains("read back as yield return"), "{text}");
}

#[test]
fn iterators_read_as_yield_return() -> Result<(), Box<dyn Error>> {
    let dll = fixture("Iterators.dll");
    // A loop with a conditional yield; `<>4__this` reads as `this`, the parameter copy as `limit`.
    let multiples = move_next(&dll, "Multiples")?;
    assert_iterator(&multiples, &["i"]);
    assert!(multiples.contains("this.step") && multiples.contains("while (i < limit)"), "{multiples}");
    assert!(!multiples.contains("<>4__this"), "{multiples}");
    // Two yields in sequence; the closing `yield break;` is dropped.
    let pair = move_next(&dll, "Pair")?;
    assert_iterator(&pair, &["first", "first + 100"]);
    assert!(!pair.contains("yield break;"), "{pair}");
    // A yield inside a nested loop.
    let grid = move_next(&dll, "Grid")?;
    assert_iterator(&grid, &["(row * columns) + column"]);
    assert!(grid.contains("while (column < columns)"), "{grid}");
    // An early `yield break`.
    let until = move_next(&dll, "Until")?;
    assert_iterator(&until, &["value"]);
    assert!(until.contains("yield break;"), "{until}");
    // An iterator of strings.
    let words = move_next(&dll, "Words")?;
    assert_iterator(&words, &["\"start\"", "\"word\"", "\"end\""]);
    assert!(words.contains("while (i < count)") && !words.contains("yield break;"), "{words}");
    Ok(())
}

#[test]
fn a_foreach_in_an_iterator_keeps_its_state_machine() -> Result<(), Box<dyn Error>> {
    // The foreach disposes its enumerator in a try/fault around the whole MoveNext and resumes in
    // state -3: the rewrite declines it, and the method prints unchanged, with its state machine.
    let doubled = move_next(&fixture("Iterators.dll"), "Doubled")?;
    assert!(!doubled.contains("yield return") && !doubled.contains("read back as yield return"), "{doubled}");
    assert!(doubled.contains("<>1__state") && doubled.contains("<>2__current"), "{doubled}");
    assert!(doubled.contains("try {") && doubled.contains("} fault {"), "{doubled}");
    Ok(())
}

#[test]
fn the_iterator_of_plain_reads_as_yield_return() -> Result<(), Box<dyn Error>> {
    // Bot.Evens in Plain.dll, read with its PDB.
    let evens = move_next(&fixture("Plain.dll"), "Evens")?;
    assert_iterator(&evens, &["i"]);
    Ok(())
}
