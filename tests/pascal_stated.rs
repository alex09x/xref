/*
 * XRef — `c --type VAR=CLASS` on a Free Pascal program (#431)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! `TItems.Add` of tests/fixtures/pascal/items.pas creates a `TItem` through a call whose result
//! has no type in the binary: its `Name` is `v_1 + 8` until the class of `v_1` is stated.

use std::path::Path;
use std::process::{Command, Output};

type Error = Box<dyn std::error::Error>;

const ADD: &str = "0x401100";

fn xref(fixture: &str, args: &[&str]) -> Result<Output, Error> {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(fixture);
    Ok(Command::new(env!("CARGO_BIN_EXE_xref")).arg("-b").arg(file).args(args).output()?)
}

fn listing(args: &[&str]) -> Result<String, Error> {
    let out = xref("pascal/items.x86_64.elf", args)?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).into_owned().into());
    }
    Ok(String::from_utf8(out.stdout)?)
}

#[test]
fn a_stated_class_names_the_fields_of_a_variable() -> Result<(), Error> {
    let plain = listing(&["c", ADD])?;
    // The constructor that makes `v_1` is given its class (#469).
    assert!(plain.contains("(&v_1->Name, arg_1)") && !plain.contains("--type"), "{plain}");
    let typed = listing(&["c", ADD, "--type", "v_1=TItems"])?;
    assert!(typed.contains("(&v_1->FList, arg_1)"), "{typed}");
    assert!(typed.contains(" *   v_1: a TItems, stated with --type\n"), "{typed}");
    let absent = listing(&["c", ADD, "--type", "arg_40=TItem"])?;
    assert!(absent.contains("arg_40: stated with --type, but this function has no arg_40"), "{absent}");
    Ok(())
}

#[test]
fn an_unknown_class_or_an_image_without_classes_is_an_error() -> Result<(), Error> {
    for (fixture, args, reason) in [
        ("pascal/items.x86_64.elf", ["c", ADD, "--type", "v_1=TNope"], "no class is named \"TNope\""),
        ("pascal/items.x86_64.elf", ["c", ADD, "--type", "v_1"], "expected VAR=CLASS"),
        ("arm64/same.arm64.macho", ["c", "0x1000008e8", "--type", "arg_1=TItem"], "this binary has none"),
        ("dotnet/Shapes.dll", ["c", "0x402050", "--type", "arg_1=TItem"], "--type names the classes of native code"),
    ] {
        let out = xref(fixture, &args)?;
        let error = String::from_utf8_lossy(&out.stderr);
        assert!(!out.status.success() && error.contains(reason), "{fixture} {args:?}: {error}");
    }
    Ok(())
}
