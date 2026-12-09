/*
 * XRef — a double returned through call;ret wrappers (#279)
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

fn build() -> Result<(tempfile::TempDir, BTreeMap<String, u64>), Box<dyn Error>> {
    let dir = tempfile::tempdir()?;
    let compile = Command::new("cc")
        .args(["-nostdlib", "-no-pie", "-Wl,--build-id=none,-e,keep"])
        .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/f64_wrapper.S"))
        .arg("-o")
        .arg(dir.path().join("wrapper"))
        .output()?;
    assert!(compile.status.success(), "{}", String::from_utf8_lossy(&compile.stderr));
    let data = fs::read(dir.path().join("wrapper"))?;
    let file = object::File::parse(&*data)?;
    let symbols = file.symbols().filter_map(|s| Some((s.name().ok()?.to_owned(), s.address()))).collect();
    Ok((dir, symbols))
}

fn c(dir: &Path, address: u64) -> Result<String, Box<dyn Error>> {
    let output = Command::new(env!("CARGO_BIN_EXE_xref"))
        .arg("-b")
        .arg(dir.join("wrapper"))
        .args(["c", &format!("{address:#x}")])
        .output()?;
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    Ok(String::from_utf8(output.stdout)?)
}

#[test]
fn a_double_passes_through_call_ret_wrappers() -> Result<(), Box<dyn Error>> {
    let (dir, symbols) = build()?;
    // `rax` holds an address before the result: still a double return.
    for function in ["compose", "through", "outer"] {
        let text = c(dir.path(), symbols[function])?;
        assert!(text.contains(&format!("f64 {function}(")), "{function}:\n{text}");
    }
    let keep = c(dir.path(), symbols["keep"])?;
    assert!(keep.contains("= outer(") && !keep.contains("= zmm0"), "{keep}");
    Ok(())
}
