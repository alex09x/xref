/*
 * XRef - a .NET assembly whose string keys a module initializer's virtual machine builds (#371)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::{error::Error, path::Path, process::Command};

/// `tests/fixtures/dotnet/RuntimeVm.dll`, built by `build_runtime_vm.sh` from `RuntimeVm.cs`.
fn run(args: &[&str]) -> Result<String, Box<dyn Error>> {
    let binary = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/dotnet/RuntimeVm.dll");
    let output = Command::new(env!("CARGO_BIN_EXE_xref")).arg("-b").arg(binary).args(args).output()?;
    assert!(output.status.success(), "{args:?}: {}", String::from_utf8_lossy(&output.stderr));
    Ok(String::from_utf8(output.stdout)?)
}

/// The address of the method `Type::name` from `sym`. The fixture looks obfuscated, so its
/// internal methods carry generated names (#387); `sym` finds them by the names they had.
fn method(name: &str) -> Result<String, Box<dyn Error>> {
    let sym = run(&["sym", name])?;
    let line = sym.lines().find(|line| line.starts_with("0x")).unwrap_or_default();
    Ok(line.split_whitespace().next().unwrap_or_default().to_owned())
}

/// `c` of `Program::name`: the string reads as its literal, and the key holder is gone.
fn c_shows(name: &str, text: &str) -> Result<(), Box<dyn Error>> {
    let address = method(&format!("Program::{name}"))?;
    assert!(!address.is_empty(), "no Program::{name}");
    let c = run(&["c", &address])?;
    assert!(c.contains(&format!("Console.WriteLine({text:?} /* decrypted */);")), "{c}");
    assert!(!c.contains("<Module>{"), "{c}");
    Ok(())
}

#[test]
fn c_decrypts_strings_with_keys_a_module_initializer_built() -> Result<(), Box<dyn Error>> {
    c_shows("Open", "open the vault")?;
    c_shows("Close", "close the vault")?;
    c_shows("Status", "vault status")
}

#[test]
fn the_key_read_through_a_union_and_a_typed_box_folds() -> Result<(), Box<dyn Error>> {
    // Key C is the low half of a number read signed through an explicit-layout union, xored with
    // its high half read unsigned, and stored only because `GetType()` of its box is `int`: a
    // wrong width, sign or box type gives another key, and the call would not decrypt.
    c_shows("Reset", "counter reset")
}

#[test]
fn refs_finds_a_call_by_its_decrypted_text() -> Result<(), Box<dyn Error>> {
    let refs = run(&["refs", "close the vault"])?;
    assert!(refs.contains("Xref.RuntimeVm.Program::") && refs.contains("call Xref.RuntimeVm.Strings::"), "{refs}");
    assert!(refs.contains("(32) /* decrypted \"close the vault\" */") && refs.ends_with("1 hits\n"), "{refs}");
    // The decryptor is internal: it carries a generated name and keeps its old one reachable.
    let sym = run(&["sym", "Strings::Get"])?;
    assert!(sym.contains("generated (was Get)"), "{sym}");
    Ok(())
}

#[test]
fn stats_counts_the_keys_and_leaves_nothing() -> Result<(), Box<dyn Error>> {
    let stats = run(&["stats"])?;
    assert!(stats.contains("4 calls decrypt to strings"), "{stats}");
    assert!(stats.contains("4 decryptor calls decrypted by 1 decryptors"), "{stats}");
    assert!(stats.contains("deobfuscation: 3 keys read from objects a module initializer built"), "{stats}");
    assert!(stats.contains("deobfuscation: nothing left"), "{stats}");
    Ok(())
}
