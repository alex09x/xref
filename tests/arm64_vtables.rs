/*
 * XRef — `path --via-vtables` on an arm64 Mach-O
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! tests/fixtures/arm64/dyn.rs built optimized for arm64 macOS (generate.py): `dyn_measure` calls
//! `area` through a `&dyn Shape` with two implementations, `dyn_pointer` calls a plain function
//! pointer. Only `--via-vtables` links the dyn call to both `area` methods, as candidates; the
//! function pointer stays unresolved.

use std::path::{Path, PathBuf};
use std::process::Command;

type Error = Box<dyn std::error::Error>;

fn input() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/arm64/dyn.arm64.macho")
}

fn xref(args: &[&str]) -> Result<String, Error> {
    let out = Command::new(env!("CARGO_BIN_EXE_xref")).arg("-b").arg(input()).args(args).output()?;
    if !out.status.success() {
        return Err(format!("xref {args:?}: {}", String::from_utf8_lossy(&out.stderr)).into());
    }
    Ok(String::from_utf8(out.stdout)?)
}

/// The address of the C-named function `name` (`_name` in the Mach-O symbol table).
fn address(name: &str) -> Result<String, Error> {
    let wanted = format!("_{name}");
    xref(&["sym", name])?
        .lines()
        .find_map(|line| line.split_once("  ").filter(|(_, symbol)| *symbol == wanted).map(|(at, _)| at.to_owned()))
        .ok_or_else(|| format!("no symbol {wanted}").into())
}

/// Lines of the chains `path` found, before its `N paths` line.
fn chains(text: &str) -> Vec<&str> {
    text.lines().take_while(|line| !line.ends_with(" paths")).collect()
}

#[test]
fn the_dispatch_is_an_indirect_call_through_a_loaded_slot() -> Result<(), Error> {
    let text = xref(&["asm", &address("dyn_measure")?])?;
    assert!(text.contains("blr"), "{text}");
    assert!(text.contains("ldr"), "{text}");
    Ok(())
}

#[test]
fn a_dyn_call_reaches_both_implementations_only_with_via_vtables() -> Result<(), Error> {
    let from = address("dyn_measure")?;
    for mark in ["square_mark", "triangle_mark"] {
        let to = address(mark)?;
        let plain = xref(&["path", "--depth", "3", &from, &to])?;
        assert!(plain.contains("0 paths"), "{mark}: {plain}");
        let text = xref(&["path", "--depth", "3", "--via-vtables", &from, &to])?;
        let found = chains(&text);
        assert!(!found.is_empty(), "{mark}: {text}");
        // Every chain starts with the dyn call, a candidate edge marked `?`.
        assert!(found.iter().all(|chain| chain.starts_with(&from) && chain.contains('?')), "{mark}: {text}");
        assert!(text.contains("dyn call sites `ldr xN, [xM, #off]; blr xN`"), "{text}");
        assert!(text.contains("? = a call through a vtable slot (`ldr xN, [xM, #off]; blr xN`)"), "{text}");
    }
    Ok(())
}

#[test]
fn a_function_pointer_in_a_register_stays_unresolved() -> Result<(), Error> {
    let from = address("dyn_pointer")?;
    for mark in ["pointer_mark", "square_mark", "triangle_mark"] {
        let text = xref(&["path", "--depth", "3", "--via-vtables", &from, &address(mark)?])?;
        assert!(chains(&text).is_empty(), "{mark}: {text}");
        assert!(text.contains("0 paths"), "{mark}: {text}");
    }
    Ok(())
}
