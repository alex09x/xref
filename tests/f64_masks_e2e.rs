/*
 * XRef — end-to-end tests of float sign and abs masks and double loads in pseudo-C (#275)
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

/// The fixture built with `cc -O2` and its function addresses, from `.symtab`.
fn build() -> Result<(tempfile::TempDir, BTreeMap<String, u64>), Box<dyn Error>> {
    let dir = tempfile::tempdir()?;
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/f64_masks.c");
    let output = Command::new("cc")
        .args(["-O2", "-fno-inline", "-fno-math-errno", "-o"])
        .arg(dir.path().join("masks"))
        .arg(source)
        .arg("-lm")
        .output()?;
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let data = fs::read(dir.path().join("masks"))?;
    let file = object::File::parse(&*data)?;
    let symbols = file.symbols().filter_map(|s| Some((s.name().ok()?.to_owned(), s.address()))).collect();
    Ok((dir, symbols))
}

fn c(dir: &Path, address: u64) -> Result<String, Box<dyn Error>> {
    let output = Command::new(env!("CARGO_BIN_EXE_xref"))
        .arg("-b")
        .arg(dir.join("masks"))
        .args(["c", &format!("{address:#x}")])
        .output()?;
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    Ok(String::from_utf8(output.stdout)?)
}

#[test]
fn sign_and_abs_masks_lift_to_negation_and_fabs() -> Result<(), Box<dyn Error>> {
    let (dir, symbols) = build()?;
    for (function, lifted) in
        [("negated", "(-"), ("magnitude", "fabs("), ("negated_f", "(-"), ("magnitude_f", "fabsf(")]
    {
        let text = c(dir.path(), symbols[function])?;
        assert!(text.contains(lifted), "{function}: {text}");
        for mask in ["/* xorpd", "/* andpd", "/* xorps", "/* andps"] {
            assert!(!text.contains(mask), "{function}: {text}");
        }
    }
    // `pxor` with a sign mask kept in the function's own code negates the double it holds.
    let text = c(dir.path(), symbols["negated_in_code"])?;
    assert!(text.contains("(-*(f64 *)(arg_0))") && !text.contains("/* pxor"), "{text}");
    // A double field read by SSE arithmetic is a double, not a u64.
    let text = c(dir.path(), symbols["negated"])?;
    assert!(text.contains("*(f64 *)(arg_0 + 8)") && !text.contains("*(u64 *)(arg_0 + 8)"), "{text}");
    // `cvtsd2si` rounds to nearest, as `lrint` does (#283).
    let rounded = c(dir.path(), symbols["rounded"])?;
    assert!(rounded.contains("lrint(") && !rounded.contains("/* cvtsd2si"), "{rounded}");
    Ok(())
}
