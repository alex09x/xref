/*
 * XRef — .NET comparisons of numbers in floating point
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

#![allow(clippy::unwrap_used, clippy::expect_used)]

//! tests/fixtures/dotnet/Reals.cs: with a NaN neither `a > b` nor `a <= b` holds, and the `.un` forms of the
//! instructions hold then (#534).

use std::{error::Error, path::Path, process::Command};

fn run(args: &[&str]) -> Result<String, Box<dyn Error>> {
    let binary = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/dotnet/Reals.dll");
    let output = Command::new(env!("CARGO_BIN_EXE_xref")).arg("-b").arg(binary).args(args).output()?;
    assert!(output.status.success(), "{args:?}: {}", String::from_utf8_lossy(&output.stderr));
    Ok(String::from_utf8(output.stdout)?)
}

/// The body of the method `name` as `c` prints it, one space for each run of blanks.
fn body(name: &str) -> Result<String, Box<dyn Error>> {
    let sym = run(&["sym", &format!("Reals::{name}")])?;
    let address = sym.split(' ').next().ok_or("no address")?;
    let text = run(&["c", address])?;
    let (_, body) = text.split_once("{\n").ok_or("no body")?;
    Ok(body.split_whitespace().collect::<Vec<_>>().join(" "))
}

#[test]
fn a_comparison_of_doubles_says_where_a_nan_goes() -> Result<(), Box<dyn Error>> {
    for (name, part) in [
        ("Far", "if (gap > limit) { "),
        ("Below", "if (!(gap >= limit)) { "),
        ("Reached", "return (gap <= limit);"),
        ("Missed", "return (!(gaps[at] < 5.0));"),
        ("Walk", "while (!(V_0 > limit)) { "),
        ("Until", "while (V_0 <= limit) { "),
        ("Clamp", "if (!(value < low)) { if (!(value > high)) { return value; }"),
        ("Choose", "if ((open && gap < limit) || Reals.Seen == 3) { "),
        ("Older", "return (left.Value < right.Value);"),
        ("Joined", "if (!((!open ? 2.5 : gaps[at]) >= limit)) { return 0; }"),
        // Integers and tests of equality turn around as before.
        ("Count", "if (left <= right) { "),
        ("Sign", "if (a == b || x == 0.0) { if (x != 1.0) { "),
    ] {
        let text = body(name)?;
        assert!(text.contains(part), "{name} has no `{part}`: {text}");
    }
    Ok(())
}
