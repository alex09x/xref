/*
 * XRef — PE32+ x86-64 input (#277)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::{error::Error, path::Path, process::Command};

/// `tests/fixtures/pe/app.exe`, built by `build.sh` next to it from `app.c` (it imports
/// `scale_by` from `lib.dll`).
fn run(args: &[&str]) -> Result<String, Box<dyn Error>> {
    let binary = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/pe/app.exe");
    let output = Command::new(env!("CARGO_BIN_EXE_xref")).arg("-b").arg(binary).args(args).output()?;
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    Ok(String::from_utf8(output.stdout)?)
}

#[test]
fn a_pe_image_reads_functions_imports_relocations_and_exports() -> Result<(), Box<dyn Error>> {
    let stats = run(&["stats"])?;
    // Only dispatch has an unwind entry. The three handlers start where the relocated table
    // points, and the entry point (a tail jump to dispatch) where the header says.
    let functions: usize = stats.split_whitespace().nth(1).and_then(|n| n.parse().ok()).unwrap_or_default();
    assert_eq!(functions, 5, "{stats}");
    assert!(stats.contains("imports 1 "), "{stats}");
    let sym = run(&["sym", "dispatch"])?;
    let dispatch = sym.split_whitespace().next().unwrap().to_owned();
    assert!(sym.contains("  dispatch\n"), "{sym}");
    let calls = run(&["calls", &dispatch])?;
    assert!(calls.contains("scale_by via "), "the import through its IAT slot:\n{calls}");
    let c = run(&["c", &dispatch])?;
    assert!(c.contains("scale_by("), "{c}");
    // `messages` is a table of relocated pointers to text that dispatch indexes.
    let refs = run(&["refs", "pe fixture ready"])?;
    assert!(refs.contains(&format!("in {dispatch} dispatch")), "{refs}");
    let info: serde_json::Value = serde_json::from_str(&run(&["query", r#"{"operation":"info"}"#])?)?;
    assert_eq!(info["image"]["format"], "pe", "{info}");
    assert_eq!(info["image"]["rva_basis"], "pe_image_base", "{info}");
    let request = format!(r#"{{"operation":"function","address":"{dispatch}"}}"#);
    let function: serde_json::Value = serde_json::from_str(&run(&["query", &request])?)?;
    assert_eq!(function["data"]["function"]["range_origin"], "pdata", "{function}");
    let warnings = function["warnings"].to_string();
    assert!(!warnings.contains("windows_x64_abi_read_as_system_v"), "{warnings}");
    assert!(c.contains("PE export"), "{c}");
    // #301: the Microsoft x64 convention. `dispatch(int which, int value)` takes ecx and edx, and
    // the entry point calls it with 41 in edx.
    assert!(c.contains("arg_0 (rcx)") && c.contains("arg_1 (rdx)"), "{c}");
    assert!(!c.contains("(rdi)") && !c.contains("arg_3"), "{c}");
    let args = run(&["args", &dispatch])?;
    assert!(args.contains("rdx=0x29") && !args.contains("rdi="), "{args}");
    Ok(())
}

#[test]
fn a_dll_reads_its_exports() -> Result<(), Box<dyn Error>> {
    let binary = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/pe/lib.dll");
    let output = Command::new(env!("CARGO_BIN_EXE_xref")).arg("-b").arg(binary).args(["sym", "scale"]).output()?;
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let sym = String::from_utf8(output.stdout)?;
    assert!(sym.contains("  scale_by\n"), "{sym}");
    Ok(())
}
