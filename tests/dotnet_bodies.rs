/*
 * XRef — a .NET library whose method bodies its module initializer writes back into the image (#413)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::{error::Error, path::Path, process::Command};

/// `xref -b tests/fixtures/dotnet/Bodies.dll ARGS`; `Bodies.dll` is built by `build_bodies.sh`.
fn run(args: &[&str]) -> Result<String, Box<dyn Error>> {
    let binary = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/dotnet/Bodies.dll");
    // Each run recovers for itself, never from what an earlier one kept on disk.
    let output = Command::new(env!("CARGO_BIN_EXE_xref"))
        .env("XREF_NO_RESULT_CACHE", "1")
        .arg("-b")
        .arg(binary)
        .args(args)
        .output()?;
    assert!(output.status.success(), "{args:?}: {}", String::from_utf8_lossy(&output.stderr));
    Ok(String::from_utf8(output.stdout)?)
}

/// `c` of the method `Type::name`, found by `sym`.
fn lifted(name: &str) -> Result<String, Box<dyn Error>> {
    let sym = run(&["sym", name])?;
    let line = sym.lines().find(|line| line.contains(&format!("{name} "))).unwrap_or_default();
    let address = line.split_whitespace().next().unwrap_or_default();
    assert!(address.starts_with("0x"), "{name}: {sym}");
    run(&["c", address])
}

#[test]
fn stats_counts_the_stubs_and_the_bodies_the_initializer_restores() -> Result<(), Box<dyn Error>> {
    let stats = run(&["stats"])?;
    // Seven stubs in the file, six written back by the module initializer, one left.
    assert!(stats.contains("stub bodies: 7 of 15 methods"), "{stats}");
    assert!(stats.contains("stub bodies restored: 6 written into the image by <Module>::.cctor, 1 left"), "{stats}");
    let left: Vec<&str> = stats.lines().filter(|line| line.starts_with("stub body ")).collect();
    assert_eq!(left.len(), 1, "{stats}");
    assert!(left[0].contains("Xref.Bodies.Tariff::Spare (ldc.i4.0; ret): <Module>::.cctor returned"), "{stats}");
    Ok(())
}

#[test]
fn c_prints_the_restored_logic_of_each_protected_method() -> Result<(), Box<dyn Error>> {
    for (method, marks) in [
        ("Tariff::Surcharge", &["23063", "15437"][..]),
        ("Tariff::Label", &["\"parcel-to-\"", "\"-depot\""][..]),
        ("Tariff::Checksum", &["2135587861", "31"][..]),
        ("Tariff::IsHeavy", &["4711"][..]),
        ("Tariff::Route", &["Math.Max", "1009"][..]),
        ("Parcel::Describe", &["\"parcel weighing \"", "\" grams\""][..]),
    ] {
        let text = lifted(method)?;
        assert!(!text.contains("stub body"), "{method}: {text}");
        for mark in marks {
            assert!(text.contains(mark), "{method} lacks {mark}: {text}");
        }
    }
    Ok(())
}

#[test]
fn c_marks_the_body_nothing_restores_as_a_stub() -> Result<(), Box<dyn Error>> {
    let text = lifted("Tariff::Spare")?;
    assert!(text.contains("// stub body (ldc.i4.0; ret), not the method's code: <Module>::.cctor"), "{text}");
    assert!(!text.contains("9001") && !text.contains("return 0;"), "{text}");
    Ok(())
}
