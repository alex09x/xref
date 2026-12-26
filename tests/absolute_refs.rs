/*
 * XRef — refs and disp find globals named by absolute operands, and say read, write or address (#445)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::{error::Error, path::Path, process::Command};

const FLAG: &str = "0x2022a0";
const COUNTER: &str = "0x2022a4";
const TABLE: &str = "0x2022a8";

/// `xref -b tests/fixtures/absolute/globals.x86_64.elf ARGS`, built by `build.sh` from `globals.s`.
fn run(args: &[&str]) -> Result<String, Box<dyn Error>> {
    let binary = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/absolute/globals.x86_64.elf");
    let output = Command::new(env!("CARGO_BIN_EXE_xref")).arg("-b").arg(binary).args(args).output()?;
    assert!(output.status.success(), "{args:?}: {}", String::from_utf8_lossy(&output.stderr));
    Ok(String::from_utf8(output.stdout)?)
}

/// The instruction and its mark of each hit, without the addresses in front.
fn hits(text: &str) -> Vec<&str> {
    text.lines().filter_map(|line| line.split_once("  in ")?.1.split_once("  ").map(|(_, rest)| rest)).collect()
}

#[test]
fn refs_lists_the_reads_and_writes_of_a_global_and_marks_them() -> Result<(), Box<dyn Error>> {
    let counter = run(&["refs", COUNTER])?;
    assert_eq!(
        hits(&counter),
        [
            "mov ecx, [0x2022a4]  ; read",
            "mov dword ptr [0x2022a4], 5  ; write",
            "mov [0x2022a4], eax  ; write",
            "add dword ptr [0x2022a4], 1  ; read+write",
            "mov rsi, 0x2022a4  ; address",
        ],
        "{counter}"
    );
    assert!(counter.ends_with("5 hits: 1 read, 2 write, 1 read+write, 1 address\n"), "{counter}");
    let flag = run(&["refs", FLAG])?;
    assert_eq!(hits(&flag), ["cmp byte ptr [0x2022a0], 0  ; read", "mov al, [0x2022a0]  ; read"], "{flag}");
    // Elements of a global array, by an index and by a base.
    let table = run(&["refs", TABLE])?;
    assert_eq!(
        hits(&table),
        ["mov eax, [rdi*4+0x2022a8]  ; read", "mov [rbx+0x2022a8], eax  ; write", "lea rdx, [0x2022a8]  ; address"],
        "{table}"
    );
    Ok(())
}

#[test]
fn disp_and_callers_see_absolute_addresses_too() -> Result<(), Box<dyn Error>> {
    let disp = run(&["disp", COUNTER])?;
    assert!(disp.contains("4 hits") && disp.contains("mov dword ptr [0x2022a4], 5"), "{disp}");
    assert!(run(&["disp", "--write", COUNTER])?.contains("3 hits"));
    // `mov rdi, offset reader` takes the function's address.
    let callers = run(&["callers", "reader"])?;
    assert!(callers.contains("address taken\n") && callers.contains("mov rdi, 0x20124b"), "{callers}");
    Ok(())
}

#[test]
fn the_query_interface_gives_the_access_of_each_reference() -> Result<(), Box<dyn Error>> {
    let query = format!(r#"{{"operation":"refs","address":"{COUNTER}"}}"#);
    let answer: serde_json::Value = serde_json::from_str(&run(&["query", &query])?)?;
    let access: Vec<&str> =
        answer["data"]["references"].as_array().unwrap().iter().filter_map(|row| row["access"].as_str()).collect();
    assert_eq!(access, ["read", "write", "write", "read+write", "address"], "{answer}");
    Ok(())
}
