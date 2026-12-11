/*
 * XRef — refs finds Free Pascal constants loaded by an absolute immediate in non-PIE code (#406)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::{error::Error, path::Path, process::Command};

/// `tests/fixtures/pascal/items.x86_64.elf`: no symtab section, names from DWARF only.
fn refs(args: &[&str]) -> Result<String, Box<dyn Error>> {
    let binary = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/pascal/items.x86_64.elf");
    let output = Command::new(env!("CARGO_BIN_EXE_xref")).arg("-b").arg(binary).arg("refs").args(args).output()?;
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    Ok(String::from_utf8(output.stdout)?)
}

fn hit_line<'a>(out: &'a str, ip: &str) -> Option<&'a str> {
    out.lines().find(|line| line.starts_with(&format!("{ip}  in ")))
}

#[test]
fn a_utf16_text_is_found_through_mov_of_its_address() -> Result<(), Box<dyn Error>> {
    let out = refs(&["order book snapshot"])?;
    assert!(out.contains("text 0x425018  \"order book snapshot\" (UTF-16)"), "{out}");
    let line = hit_line(&out, "0x4011c5").unwrap_or_else(|| panic!("{out}"));
    assert!(line.contains("Report") && line.contains("mov rdi, 0x425018"), "{out}");
    assert!(!out.contains("\n0 hits"), "{out}");

    let out = refs(&["verbose report"])?;
    let line = hit_line(&out, "0x4011de").unwrap_or_else(|| panic!("{out}"));
    assert!(line.contains("Report") && line.contains("mov rdi, 0x425058"), "{out}");
    Ok(())
}

#[test]
fn an_address_is_found_as_an_immediate_and_small_numbers_are_not() -> Result<(), Box<dyn Error>> {
    let out = refs(&["0x425018"])?;
    assert!(hit_line(&out, "0x4011c5").is_some_and(|line| line.contains("Report")), "{out}");

    for small in ["0x8", "0x18", "0x1"] {
        let out = refs(&[small])?;
        assert!(hit_line(&out, "0x4011c5").is_none() && hit_line(&out, "0x4011de").is_none(), "{small}: {out}");
    }
    Ok(())
}
