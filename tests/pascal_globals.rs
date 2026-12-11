/*
 * XRef — Free Pascal globals named by their DWARF variables in `c` and `sym --data` (#409)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::{error::Error, path::Path, process::Command};

/// `xref -b tests/fixtures/pascal/<fixture> ARGS`, which must succeed.
fn run(fixture: &str, args: &[&str]) -> Result<String, Box<dyn Error>> {
    let binary = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/pascal").join(fixture);
    let output = Command::new(env!("CARGO_BIN_EXE_xref")).arg("-b").arg(binary).args(args).output()?;
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    Ok(String::from_utf8(output.stdout)?)
}

/// The pseudo-C of the function `sym` names exactly `name`.
fn c(fixture: &str, name: &str) -> Result<String, Box<dyn Error>> {
    let sym = run(fixture, &["sym", name])?;
    let addr = sym
        .lines()
        .find_map(|line| line.strip_suffix(&format!("  {name}")))
        .ok_or_else(|| format!("no function {name}:\n{sym}"))?;
    run(fixture, &["c", addr])
}

const ITEMS: &str = "items.x86_64.elf";

#[test]
fn c_reads_globals_by_their_dwarf_names() -> Result<(), Box<dyn Error>> {
    let report = c(ITEMS, "Report")?;
    assert!(report.contains("if (Verbose != 0)"), "{report}");
    assert!(!report.contains("0x4302e0"), "{report}");

    let set_price = c(ITEMS, "SetPrice")?;
    assert!(set_price.contains("(Items, arg_0)"), "{set_price}");
    assert!(!set_price.contains("*(u64 *)(0x4302b0)"), "{set_price}");

    let note = c(ITEMS, "Note")?;
    assert!(note.contains("Threshold"), "{note}");
    assert!(note.contains("Turnover = (Turnover + 1)"), "{note}");
    assert!(!note.contains("(0x4302c0)") && !note.contains("(0x4302d0)"), "{note}");
    Ok(())
}

#[test]
fn sym_data_finds_a_variable_by_name_or_by_address() -> Result<(), Box<dyn Error>> {
    for query in ["Verbose", "0x4302e0"] {
        let found = run(ITEMS, &["sym", "--data", query])?;
        assert!(found.contains("0x4302e0  Verbose  size 1  Boolean\n"), "{query}:\n{found}");
        assert!(found.ends_with("1 variables\n"), "{query}:\n{found}");
    }
    let items = run(ITEMS, &["sym", "--data", "Items"])?;
    assert!(items.contains("0x4302b0  Items  size 8  TItems\n"), "{items}");
    let none = run(ITEMS, &["sym", "--data", "NoSuchVariable"])?;
    assert_eq!(none, "0 variables\n");
    Ok(())
}

/// With the symtab section kept, the DWARF name of the same address wins over `U_$P$STOCK_$$_VERBOSE`.
#[test]
fn dwarf_names_win_over_symtab_objects() -> Result<(), Box<dyn Error>> {
    let found = run("items.symtab.x86_64.elf", &["sym", "--data", "0x4302e0"])?;
    assert!(found.contains("  Verbose  size 1  Boolean\n"), "{found}");
    assert!(found.ends_with("1 variables\n"), "{found}");
    Ok(())
}
