/*
 * XRef — 32-bit x86 input: PE32 and ELF32 i386, read for navigation (#349)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::{error::Error, path::Path, process::Command};

/// `xref -b tests/fixtures/i386/<fixture> <args>`. The fixtures are built by `build.sh` next to
/// them from `app.c` (the PE32 one imports `scale_by` from `lib.dll`).
fn xref(fixture: &str, args: &[&str]) -> std::process::Output {
    let binary = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/i386").join(fixture);
    Command::new(env!("CARGO_BIN_EXE_xref")).arg("-b").arg(binary).args(args).output().expect("xref runs")
}

fn run(fixture: &str, args: &[&str]) -> Result<String, Box<dyn Error>> {
    let output = xref(fixture, args);
    assert!(output.status.success(), "{args:?}: {}", String::from_utf8_lossy(&output.stderr));
    Ok(String::from_utf8(output.stdout)?)
}

fn functions(stats: &str) -> usize {
    stats.split_whitespace().nth(1).and_then(|n| n.parse().ok()).unwrap_or_default()
}

/// The address `sym` gives `name`.
fn address(fixture: &str, name: &str) -> Result<String, Box<dyn Error>> {
    let sym = run(fixture, &["sym", name])?;
    assert!(sym.contains(&format!("  {name}\n")), "{sym}");
    Ok(sym.split_whitespace().next().unwrap().to_owned())
}

/// `c` lifts x86-64 code only: it stops with the commands a 32-bit image answers.
fn refuses_lifting(fixture: &str, function: &str) {
    let output = xref(fixture, &["c", function]);
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains(
            "this command reads x86-64 code; on a 32-bit x86 image xref answers func, sym, refs, callers, calls, asm, stats, deps and data"
        ),
        "{stderr}"
    );
}

#[test]
fn a_pe32_image_reads_functions_imports_relocations_and_exports() -> Result<(), Box<dyn Error>> {
    let stats = run("app.exe", &["stats"])?;
    // No `.pdata` on x86: the entry point, the export, the three handlers the relocated table
    // points to, announce (called) and run (the entry point's tail jump).
    assert_eq!(functions(&stats), 7, "{stats}");
    assert!(stats.contains("imports 1 "), "{stats}");
    let dispatch = address("app.exe", "dispatch")?;
    let func = run("app.exe", &["func", &dispatch])?;
    assert!(func.contains(&dispatch), "{func}");
    let asm = run("app.exe", &["asm", &dispatch])?;
    assert!(asm.contains("push ebp") && asm.contains("mov ebp, esp"), "{asm}");
    let calls = run("app.exe", &["calls", &dispatch])?;
    assert!(calls.contains("scale_by via 0x402094"), "the import through its IAT slot:\n{calls}");
    let callers = run("app.exe", &["callers", "scale_by"])?;
    assert!(callers.contains(&format!("in {dispatch} dispatch")), "{callers}");
    // announce names the string by its absolute address; dispatch calls announce.
    let refs = run("app.exe", &["refs", "i386 fixture ready"])?;
    let announce = refs.lines().find(|line| line.contains("mov ecx, 0x")).expect("the string's user");
    let announce = announce.split_whitespace().nth(2).unwrap();
    let callers = run("app.exe", &["callers", announce])?;
    assert!(callers.contains(&format!("in {dispatch} dispatch")), "{callers}");
    refuses_lifting("app.exe", &dispatch);
    Ok(())
}

#[test]
fn a_pe32_dll_reads_its_exports() -> Result<(), Box<dyn Error>> {
    address("lib.dll", "scale_by")?;
    Ok(())
}

#[test]
fn an_elf32_image_reads_functions_from_its_unwind_entries() -> Result<(), Box<dyn Error>> {
    let stats = run("app.elf", &["stats"])?;
    assert_eq!(functions(&stats), 8, "{stats}");
    let announce = address("app.elf", "announce")?;
    let dispatch = address("app.elf", "dispatch")?;
    let func = run("app.elf", &["func", &announce])?;
    assert!(func.contains("announce"), "{func}");
    let asm = run("app.elf", &["asm", &announce])?;
    assert!(asm.contains("push ebp") && asm.contains("mov eax, [ebp+8]"), "{asm}");
    assert!(asm.contains("\"i386 fixture ready\""), "the string by its immediate address:\n{asm}");
    let refs = run("app.elf", &["refs", "i386 fixture ready"])?;
    assert!(refs.contains(&format!("in {announce} announce")), "{refs}");
    let callers = run("app.elf", &["callers", &announce])?;
    assert!(callers.contains(&format!("in {dispatch} dispatch")), "{callers}");
    let calls = run("app.elf", &["calls", &dispatch])?;
    assert!(calls.contains(&format!("{announce} announce")) && calls.contains("scale_by"), "{calls}");
    refuses_lifting("app.elf", &announce);
    Ok(())
}
