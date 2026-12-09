/*
 * XRef — division and remainder by a constant in pseudo-C, on what cc -O2 emits (#282)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

#![cfg(all(target_os = "linux", target_arch = "x86_64"))]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use object::{Object, ObjectSymbol};
use std::{error::Error, fs, path::Path, process::Command};

#[test]
fn constant_divisions_read_as_division_and_remainder() -> Result<(), Box<dyn Error>> {
    let dir = tempfile::tempdir()?;
    let compile = Command::new("cc")
        .args(["-O2", "-o"])
        .arg(dir.path().join("division"))
        .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/magic_division.c"))
        .output()?;
    assert!(compile.status.success(), "{}", String::from_utf8_lossy(&compile.stderr));
    let data = fs::read(dir.path().join("division"))?;
    let file = object::File::parse(&*data)?;
    for (function, expected) in [
        ("div7", "/ 7)"),
        ("mod6000", "% 6000)"),
        ("mod5", "% 5)"),
        ("div800", "/ 800)"),
        ("udiv10", "/ 10)"),
        ("umod1000", "% 1000)"),
        ("ldiv1000", "/ 1000)"),
        ("uldiv60", "/ 60)"),
    ] {
        let address = file.symbols().find(|s| s.name() == Ok(function)).map(|s| s.address()).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_xref"))
            .arg("-b")
            .arg(dir.path().join("division"))
            .args(["c", &format!("{address:#x}")])
            .output()?;
        let text = String::from_utf8(output.stdout)?;
        assert!(text.contains(expected) && !text.contains(" >> "), "{function}:\n{text}");
    }
    Ok(())
}
