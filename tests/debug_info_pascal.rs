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

/// Without `.symtab` and DWARF names, the RTTI still names the methods a class brings to its VMT
/// (#276). The unwind table stays, as `.eh_frame` does in a stripped FPC 3.3 binary.
#[cfg(target_os = "linux")]
#[test]
fn a_fully_stripped_pascal_binary_names_its_vmt_methods() -> Result<(), Box<dyn Error>> {
    let dir = tempfile::tempdir()?;
    let stripped = dir.path().join("shapes.stripped");
    let objcopy = if cfg!(target_arch = "aarch64") { "x86_64-linux-gnu-objcopy" } else { "objcopy" };
    let strip = Command::new(objcopy)
        .args(["--strip-all", "--keep-section=.debug_frame"])
        .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/pascal/shapes.x86_64.elf"))
        .arg(&stripped)
        .output()?;
    assert!(strip.status.success(), "{}", String::from_utf8_lossy(&strip.stderr));
    let xref = |args: &[&str]| -> Result<String, Box<dyn Error>> {
        let output = Command::new(env!("CARGO_BIN_EXE_xref")).arg("-b").arg(&stripped).args(args).output()?;
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        Ok(String::from_utf8(output.stdout)?)
    };
    let stats = xref(&["stats"])?;
    assert!(stats.contains("names from Free Pascal RTTI"), "{stats}");
    let sym = xref(&["sym", "."])?;
    // Area is slot 13, which TShape brings and TCircle overrides; TObject brings the first 13.
    for name in ["TShape.virtual13", "TCircle.virtual13", "TObject.Destroy", "TObject.NewInstance"] {
        assert!(sym.contains(&format!("  {name}\n")), "{name}:\n{sym}");
    }
    Ok(())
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
    // `-Value * FScale` and `Abs(Value) * FScale`: masks from `.data` (#275), the field named by
    // the property that reads it (#276).
    assert!(c.contains("(-arg_f0) * arg_0->Scale") && c.contains("fabs(arg_f0) * arg_0->Scale"), "{c}");

    // #276: the classes from their VMTs and RTTI, and the fields of `Self` by published property.
    let classes = run(&["classes", "Shape", "--properties"])?;
    assert!(classes.contains("  TShape  size 0x18  parent TObject  unit shapes  2 properties"), "{classes}");
    assert!(classes.contains("  Scale  read field 0x8  write field 0x8"), "{classes}");
    let circle = run(&["classes", "TCircle", "--properties", "--methods"])?;
    assert!(circle.contains("parent TShape") && circle.contains("  Radius  read field 0x18"), "{circle}");
    assert!(circle.contains(&format!("  {} TCircle.Area", symbols["TCircle.Area"])), "{circle}");
    assert!(c.contains("self: arg_0, a TShape") && c.contains("fabs(arg_f0) * arg_0->Scale"), "{c}");
    let area = run(&["c", &symbols["TCircle.Area"]])?;
    assert!(area.contains("arg_0->Radius"), "{area}");
    // `FRadius * FRadius * 3.14159 * FScale` goes through the x87 unit: an extended constant (#283).
    assert!(area.contains("3.14159") && !area.contains("/* fld") && !area.contains("/* fmulp"), "{area}");
    // The parity test before `Value > FLimit` is not needed in C (#281).
    assert!(!c.contains("isnan"), "{c}");
    // `Shapes[I].Area`: a call through slot 13 of some class's VMT; a runtime class with that slot
    // is a candidate too, since the object's class is not known.
    let total = &symbols["Total"];
    let calls = run(&["calls", total])?;
    assert!(calls.contains("-> virtual slot 13 (+0xc8): TShape.Area, TCircle.Area, 0x"), "{calls}");
    let total_c = run(&["c", total])?;
    assert!(total_c.contains("/* virtual slot 13 (+0xc8): TShape.Area, TCircle.Area"), "{total_c}");

    let info: serde_json::Value = serde_json::from_str(&run(&["query", r#"{"operation":"info"}"#])?)?;
    let triage = &info["data"]["triage"];
    assert_eq!(triage["language"], "pascal", "{triage}");
    assert_eq!(triage["stripped"], false, "{triage}");
    assert!(triage["debug_info"]["producer"].as_str().unwrap().starts_with("Free Pascal 3.2.2"), "{triage}");
    Ok(())
}
