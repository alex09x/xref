/*
 * XRef — fields of objects a Free Pascal function returns or a dynamic array holds, by DWARF (#408)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::{error::Error, path::Path, process::Command};

/// `xref -b tests/fixtures/pascal/<binary> <args>`.
fn run(binary: &str, args: &[&str]) -> Result<String, Box<dyn Error>> {
    let binary = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/pascal").join(binary);
    let output = Command::new(env!("CARGO_BIN_EXE_xref")).arg("-b").arg(binary).args(args).output()?;
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    Ok(String::from_utf8(output.stdout)?)
}

/// The start of the function `sym` lists as `name`.
fn address(binary: &str, name: &str) -> Result<String, Box<dyn Error>> {
    let listed = run(binary, &["sym", ""])?;
    let found = listed.lines().filter_map(|line| line.split_once("  ")).find(|(_, symbol)| *symbol == name);
    Ok(found.unwrap_or_else(|| panic!("{name} in {listed}")).0.to_owned())
}

#[test]
fn an_object_returned_by_a_function_with_a_dwarf_class_type_reads_its_fields_by_name() -> Result<(), Box<dyn Error>> {
    let binary = "items.x86_64.elf";
    let c = run(binary, &["c", &address(binary, "SetPrice")?])?;
    for named in ["->Price = ", "->Found = ", "->Hits"] {
        assert!(c.contains(named), "{named}:\n{c}");
    }
    for raw in ["ptr_1 + 16", "+ 24)", "+ 28)"] {
        assert!(!c.contains(raw), "{raw}:\n{c}");
    }
    assert!(c.contains("TItem *ptr_1 = TItems.ItemByName("), "{c}");
    Ok(())
}

#[test]
fn an_element_of_a_dynamic_array_of_objects_reads_its_fields_by_name() -> Result<(), Box<dyn Error>> {
    let binary = "items.x86_64.elf";
    let c = run(binary, &["c", &address(binary, "TItems.ItemByName")?])?;
    assert!(c.contains("arg_0->FList[") && c.contains("]->Name"), "{c}");
    Ok(())
}
