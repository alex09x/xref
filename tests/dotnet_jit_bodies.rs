/*
 * XRef — a .NET library whose method bodies a JIT compileMethod hook swaps in (#413)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::{error::Error, path::Path, process::Command};

/// `xref -b tests/fixtures/dotnet/JitBodies.dll ARGS`; `JitBodies.dll` is built by
/// `build_jit_bodies.sh`.
fn run(args: &[&str]) -> Result<String, Box<dyn Error>> {
    let binary = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/dotnet/JitBodies.dll");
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

/// The address of the method `Type::name`, found by `sym`.
fn address(name: &str) -> Result<String, Box<dyn Error>> {
    let sym = run(&["sym", name])?;
    let line = sym.lines().find(|line| line.contains(&format!("{name} "))).unwrap_or_default();
    let address = line.split_whitespace().next().unwrap_or_default();
    assert!(address.starts_with("0x"), "{name}: {sym}");
    Ok(address.to_owned())
}

#[test]
fn stats_counts_the_bodies_the_hook_table_gives() -> Result<(), Box<dyn Error>> {
    let stats = run(&["stats"])?;
    // Seven stubs in the file, six in the hook's table, one left.
    assert!(stats.contains("stub bodies: 7 of 17 methods"), "{stats}");
    assert!(
        stats.contains("stub bodies restored: 6 through the JIT hook table <Module>::.cctor built, 1 left"),
        "{stats}"
    );
    assert!(!stats.contains("written into the image"), "{stats}");
    let left: Vec<&str> = stats.lines().filter(|line| line.starts_with("stub body ")).collect();
    assert_eq!(left.len(), 1, "{stats}");
    assert!(left[0].contains("Xref.JitBodies.Ledger::Spare (ldc.i4.0; ret): <Module>::.cctor returned"), "{stats}");
    Ok(())
}

#[test]
fn c_prints_the_real_logic_of_each_hooked_method() -> Result<(), Box<dyn Error>> {
    for (method, marks) in [
        ("Ledger::Balance", &["48271", "7487"][..]),
        ("Ledger::Account", &["\"acct-\"", "\"-north\""][..]),
        ("Ledger::Digest", &["1821285621", "131"][..]),
        ("Ledger::IsLarge", &["77777"][..]),
        ("Ledger::Spread", &["Math.Abs", "4093"][..]),
        ("Invoice::Summary", &["\"invoice of \"", "\" units\""][..]),
    ] {
        let text = run(&["c", &address(method)?])?;
        assert!(!text.contains("stub body"), "{method}: {text}");
        for mark in marks {
            assert!(text.contains(mark), "{method} lacks {mark}: {text}");
        }
    }
    // `asm` and `calls` read the swapped-in code too.
    let asm = run(&["asm", &address("Ledger::Spread")?])?;
    assert!(asm.contains("4093") || asm.contains("0xffd"), "{asm}");
    let calls = run(&["calls", &address("Ledger::Spread")?])?;
    assert!(calls.contains("Math::Abs"), "{calls}");
    Ok(())
}

#[test]
fn c_marks_the_stub_the_table_has_no_entry_for() -> Result<(), Box<dyn Error>> {
    let text = run(&["c", &address("Ledger::Spare")?])?;
    assert!(text.contains("// stub body (ldc.i4.0; ret), not the method's code: <Module>::.cctor"), "{text}");
    assert!(!text.contains("6007"), "{text}");
    Ok(())
}
