/*
 * XRef — a Free Pascal binary that keeps its .symtab: DWARF names first, the mangled symbols read as names
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::{error::Error, path::Path, process::Command};

fn xref(binary: &Path, args: &[&str]) -> Result<String, Box<dyn Error>> {
    let output = Command::new(env!("CARGO_BIN_EXE_xref")).arg("-b").arg(binary).args(args).output()?;
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    Ok(String::from_utf8(output.stdout)?)
}

/// `tests/fixtures/pascal/items.symtab.x86_64.elf`, built by `build_items.sh` from `items.pas`.
fn fixture() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/pascal/items.symtab.x86_64.elf")
}

/// With both, the routines DWARF describes take its names, not `P$STOCK_$$_REPORT`.
#[test]
fn dwarf_names_win_over_free_pascal_symbols() -> Result<(), Box<dyn Error>> {
    let sym = xref(&fixture(), &["sym", "Report"])?;
    assert!(sym.contains("0x4011c0  Report"), "{sym}");
    let c = xref(&fixture(), &["c", "0x401290"])?;
    assert!(c.contains("SetPrice — 0x401290") && c.contains("DWARF debug info"), "{c}");
    assert!(c.contains("TItems.ItemByName(") && !c.contains("raw symbol"), "{c}");
    Ok(())
}

/// Without DWARF, the mangled `.symtab` names still read as the routines and methods they name.
#[cfg(target_os = "linux")]
#[test]
fn free_pascal_symbols_read_as_routine_and_method_names() -> Result<(), Box<dyn Error>> {
    let dir = tempfile::tempdir()?;
    let bare = dir.path().join("items.nodebug");
    // FPC 3.2.2 writes no `.eh_frame`: its `.debug_frame` still bounds the functions.
    let objcopy = if cfg!(target_arch = "aarch64") { "x86_64-linux-gnu-objcopy" } else { "objcopy" };
    let strip = Command::new(objcopy)
        .args(["--strip-debug", "--keep-section=.debug_frame"])
        .arg(fixture())
        .arg(&bare)
        .output()?;
    assert!(strip.status.success(), "{}", String::from_utf8_lossy(&strip.stderr));
    let sym = xref(&bare, &["sym", "TITEMS.ITEMBYNAME"])?;
    assert!(sym.contains("0x401090  TITEMS.ITEMBYNAME"), "{sym}");
    let c = xref(&bare, &["c", "0x401290"])?;
    assert!(c.contains("SETPRICE — 0x401290") && c.contains("Free Pascal symbol"), "{c}");
    assert!(c.contains("TITEMS.ITEMBYNAME(") && !c.contains("raw symbol"), "{c}");
    // Unit variables read the same way: `U_$P$STOCK_$$_VERBOSE` is VERBOSE (#409).
    let data = xref(&bare, &["sym", "--data", "0x4302e0"])?;
    assert!(data.contains("0x4302e0  VERBOSE"), "{data}");
    let report = xref(&bare, &["c", "0x4011c0"])?;
    assert!(report.contains("if (VERBOSE != 0)"), "{report}");
    Ok(())
}
