/*
 * XRef — Free Pascal records with extended RTTI, the global records of a program, interface thunks (#450)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

#![allow(clippy::unwrap_used, clippy::expect_used)]

//! tests/fixtures/pascal/records.s writes the RTTI by hand: a `TConfig` with a `TServer` in it, one
//! global `TConfig` that `init` passes to `fpc_initialize`, and the thunk of an interface.

use std::{error::Error, path::Path, process::Command};

fn run(args: &[&str]) -> Result<String, Box<dyn Error>> {
    let binary = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/pascal/records.x86_64.elf");
    let output = Command::new(env!("CARGO_BIN_EXE_xref")).arg("-b").arg(binary).args(args).output()?;
    assert!(output.status.success(), "{args:?}: {}", String::from_utf8_lossy(&output.stderr));
    Ok(String::from_utf8(output.stdout)?)
}

/// The address `sym` gives for exactly `name`.
fn address(name: &str) -> Result<String, Box<dyn Error>> {
    let sym = run(&["sym", name])?;
    let line = sym.lines().find(|line| line.split_whitespace().nth(1) == Some(name));
    Ok(line.and_then(|line| line.split_whitespace().next()).ok_or_else(|| sym.clone())?.to_owned())
}

#[test]
fn classes_lists_records_with_their_fields_and_globals() -> Result<(), Box<dyn Error>> {
    let all = run(&["classes", "--fields"])?;
    assert!(all.contains("  TServer  record  size 0x10  2 fields\n  +0x0  Host  UnicodeString\n"), "{all}");
    assert!(all.contains("  TConfig  record  size 0x20  3 fields  global at 0x202530\n"), "{all}");
    assert!(all.contains("  +0x8  Server  TServer (record, 0x10 bytes, 2 named)\n  +0x18  Limit  LongInt\n"), "{all}");
    assert!(all.ends_with("0 classes, 2 records\n"), "{all}");
    // A substring takes both, the exact name one, and an exact part of a name none.
    assert!(run(&["classes", "e"])?.ends_with("0 classes, 1 record\n"));
    assert!(run(&["classes", "TConfig", "--exact"])?.ends_with("0 classes, 1 record\n"));
    assert!(run(&["classes", "TConf", "--exact"])?.ends_with("0 classes\n"));
    Ok(())
}

#[test]
fn c_names_the_fields_of_a_global_record() -> Result<(), Box<dyn Error>> {
    let check = run(&["c", &address("check")?])?;
    assert!(check.contains("if (TConfig_202530.Enabled != 0) {"), "{check}");
    assert!(check.contains("TConfig_202530.Limit = TConfig_202530.Server.Port;"), "{check}");
    assert!(check.contains("connect(&TConfig_202530.Server);"), "{check}");
    let data = run(&["sym", "--data", "TConfig"])?;
    assert!(data.contains("0x202530  TConfig_202530  size 32  TConfig\n"), "{data}");
    Ok(())
}

#[test]
fn a_record_is_stated_for_a_parameter_or_an_address() -> Result<(), Box<dyn Error>> {
    let connect = address("connect")?;
    let typed = run(&["c", &connect, "--type", "arg_0=TServer"])?;
    assert!(typed.contains("return (arg_0->Host + arg_0->Port);"), "{typed}");
    assert!(typed.contains(" *   arg_0: a TServer, stated with --type\n"), "{typed}");
    let placed = run(&["c", &address("check")?, "--type", "0x202538=TServer"])?;
    assert!(placed.contains("connect(&TServer_202538);"), "{placed}");
    assert!(placed.contains(" *   0x202538: a TServer, stated with --type\n"), "{placed}");
    Ok(())
}

#[test]
fn an_interface_thunk_is_code_that_calls_its_method() -> Result<(), Box<dyn Error>> {
    let stats = run(&["stats"])?;
    assert!(stats.contains("interface thunks 1 found between the functions"), "{stats}");
    let callers = run(&["callers", &address("TService.Run")?])?;
    assert!(callers.contains(" thunk_18_TService.Run  jmp 0x"), "{callers}");
    Ok(())
}
