/*
 * XRef — function pointers in the data of a position-dependent executable (#278)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

#![cfg(all(target_os = "linux", target_arch = "x86_64"))]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use object::{Object, ObjectSymbol};
use std::{collections::BTreeMap, error::Error, fs, path::Path, process::Command};

/// `vtables.c` linked at a fixed address (`-no-pie`): its vtables hold plain function addresses,
/// with no relocation naming them. Returns the stripped binary and the unstripped one's symbols.
fn build() -> Result<(tempfile::TempDir, BTreeMap<String, u64>), Box<dyn Error>> {
    let dir = tempfile::tempdir()?;
    let compile = Command::new("cc")
        .args(["-O2", "-fno-pie", "-no-pie", "-fno-jump-tables", "-fno-tree-switch-conversion"])
        .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/vtables.c"))
        .arg("-o")
        .arg(dir.path().join("vtables"))
        .output()?;
    assert!(compile.status.success(), "{}", String::from_utf8_lossy(&compile.stderr));
    let strip = Command::new("objcopy")
        .arg("--strip-all")
        .arg(dir.path().join("vtables"))
        .arg(dir.path().join("vtables.stripped"))
        .output()?;
    assert!(strip.status.success(), "{}", String::from_utf8_lossy(&strip.stderr));
    let data = fs::read(dir.path().join("vtables"))?;
    let file = object::File::parse(&*data)?;
    let symbols = file.symbols().filter_map(|s| Some((s.name().ok()?.to_owned(), s.address()))).collect();
    Ok((dir, symbols))
}

fn run(dir: &Path, args: &[&str]) -> Result<String, Box<dyn Error>> {
    let output =
        Command::new(env!("CARGO_BIN_EXE_xref")).arg("-b").arg(dir.join("vtables.stripped")).args(args).output()?;
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    Ok(String::from_utf8(output.stdout)?)
}

#[test]
fn function_pointers_in_data_are_found_without_relocations() -> Result<(), Box<dyn Error>> {
    let (dir, symbols) = build()?;
    let stats = run(dir.path(), &["stats"])?;
    assert!(stats.contains("pointers: function starts found in data"), "{stats}");
    assert!(!stats.contains("pointers 0 "), "{stats}");
    // The vtable slot holding `add_one` is a reference to it.
    let add_one = symbols["add_one"];
    let callers = run(dir.path(), &["callers", &format!("{add_one:#x}")])?;
    assert!(callers.contains(&format!(" -> {add_one:#x}")), "{callers}");
    // `table` reads each vtable's function slot as a pointer to its handler.
    for (vtable, handler) in [("V0", "add_one"), ("V3", "square")] {
        let text = run(dir.path(), &["table", &format!("{:#x}", symbols[vtable]), "--stride", "32", "--count", "1"])?;
        assert!(text.contains(&format!("-> {:#x}", symbols[handler])), "{vtable}:\n{text}");
    }
    Ok(())
}
