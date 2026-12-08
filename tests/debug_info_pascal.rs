/*
 * XRef — a Free Pascal binary without .symtab and .eh_frame, read through its DWARF (#274)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::{collections::BTreeMap, error::Error, path::Path, process::Command};

/// `tests/fixtures/pascal/shapes.x86_64.elf`, built by `build.sh` next to it from `shapes.pas`.
fn run(args: &[&str]) -> Result<String, Box<dyn Error>> {
    let binary = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/pascal/shapes.x86_64.elf");
    let output = Command::new(env!("CARGO_BIN_EXE_xref")).arg("-b").arg(binary).args(args).output()?;
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    Ok(String::from_utf8(output.stdout)?)
}

/// The functions `sym` lists, by name.
fn symbols() -> Result<BTreeMap<String, String>, Box<dyn Error>> {
    let listed = run(&["sym", ""])?;
    Ok(listed
        .lines()
        .filter_map(|line| line.split_once("  "))
        .map(|(address, name)| (name.to_owned(), address.to_owned()))
        .collect())
}

#[test]
fn pascal_methods_are_named_by_class_and_placed_in_their_unit() -> Result<(), Box<dyn Error>> {
    // Free Pascal 3.2.2 writes `.debug_frame` and no `.eh_frame`: the functions are still bounded.
    let stats = run(&["stats"])?;
    assert!(stats.contains("names from DWARF (no .symtab)") && stats.contains("pascal"), "{stats}");
    assert!(!stats.starts_with("functions 0 "), "{stats}");

    let symbols = symbols()?;
    for name in ["TShape.Area", "TShape.Signed", "TCircle.Area", "Total", "$main"] {
        assert!(symbols.contains_key(name), "{name} in {symbols:?}");
    }
    let signed = &symbols["TShape.Signed"];
    let func = run(&["func", signed])?;
    assert!(func.contains("  TShape.Signed  shapes.pas:"), "{func}");
    let src = run(&["src", signed])?;
    assert!(src.lines().next().unwrap().ends_with(" TShape.Signed") && src.contains("shapes.pas:4"), "{src}");

    let main = &symbols["$main"];
    let calls = run(&["calls", main])?;
    assert!(calls.contains(&format!("{} Total", symbols["Total"])), "{calls}");
    // The RTL has no names but `.debug_frame` bounds its functions (its padded FDEs read right).
    assert!(!calls.contains("(no function)"), "{calls}");
    let c = run(&["c", main])?;
    assert!(c.contains("Total(") && c.contains("DWARF debug info"), "{c}");
    let c = run(&["c", signed])?;
    assert!(c.contains("TShape.Signed(") && c.contains(" *   source: shapes.pas:"), "{c}");
    // `-Value * FScale` and `Abs(Value) * FScale`: masks from `.data`, the field read as a double (#275).
    assert!(c.contains("(-arg_f0) * *(f64 *)(arg_0 + 8)") && c.contains("fabs(arg_f0) * *(f64 *)(arg_0 + 8)"), "{c}");

    let info: serde_json::Value = serde_json::from_str(&run(&["query", r#"{"operation":"info"}"#])?)?;
    let triage = &info["data"]["triage"];
    assert_eq!(triage["language"], "pascal", "{triage}");
    assert_eq!(triage["stripped"], false, "{triage}");
    assert!(triage["debug_info"]["producer"].as_str().unwrap().starts_with("Free Pascal 3.2.2"), "{triage}");
    Ok(())
}
