/*
 * XRef — an obfuscated .NET assembly: folded constants, proxy calls and decrypted strings (#371)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::{error::Error, path::Path, process::Command};

/// `tests/fixtures/dotnet/Obfuscated.dll`, built by `build_obfuscated.sh` from `Obfuscated.cs`.
fn run(args: &[&str]) -> Result<String, Box<dyn Error>> {
    let binary = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/dotnet/Obfuscated.dll");
    let output = Command::new(env!("CARGO_BIN_EXE_xref")).arg("-b").arg(binary).args(args).output()?;
    assert!(output.status.success(), "{args:?}: {}", String::from_utf8_lossy(&output.stderr));
    Ok(String::from_utf8(output.stdout)?)
}

/// The address of the method `Type::name` from `sym`.
fn method(name: &str) -> Result<String, Box<dyn Error>> {
    let sym = run(&["sym", name])?;
    let line = sym.lines().find(|line| line.contains(&format!("{name} "))).unwrap_or_default();
    Ok(line.split_whitespace().next().unwrap_or_default().to_owned())
}

#[test]
fn c_folds_constants_over_literals_and_constant_static_fields() -> Result<(), Box<dyn Error>> {
    // ((K.A - K.B) ^ 0x2C) + (~K.C << 2) - (byte)K.D, with A, B, C and D set once in K's cctor.
    let mask = run(&["c", &method("Program::Mask")?])?;
    assert!(mask.contains("return 648;"), "{mask}");
    // A 64-bit field and a widened literal fold in 64 bits.
    let wide = run(&["c", &method("Program::Wide")?])?;
    assert!(wide.contains("return 4294967344L;"), "{wide}");
    // A field stored outside its static constructor stays a field.
    let unfolded = run(&["c", &method("Program::Unfolded")?])?;
    assert!(unfolded.contains("return (Program.Counter ^ 44);"), "{unfolded}");
    Ok(())
}

#[test]
fn c_names_proxy_targets_and_decrypted_strings() -> Result<(), Box<dyn Error>> {
    let main = run(&["c", &method("Program::Main")?])?;
    assert!(main.contains("Calc.Add(2, 3) /* via Stubs.P0 */"), "{main}");
    assert!(main.contains("Calc.Measure(\"connect failed\" /* decrypted */) /* via Stubs.P1 */"), "{main}");
    assert!(main.contains("Calc.Print(\"retry later\" /* decrypted */) /* via Stubs.P2 */;"), "{main}");
    assert!(main.contains("\"settings.json\" /* decrypted */"), "{main}");
    assert!(main.contains("/* via Stubs.P3 */") && main.contains("Calc.Mix("), "{main}");
    Ok(())
}

#[test]
fn calls_and_callers_follow_stubs() -> Result<(), Box<dyn Error>> {
    let main = method("Program::Main")?;
    let calls = run(&["calls", &main])?;
    let add = method("Calc::Add")?;
    assert!(calls.contains(&format!("call Xref.Obfuscated.Calc::Add ({add}) /* via Stubs.P0 */")), "{calls}");
    assert!(calls.contains("call Xref.Obfuscated.Calc::Print") && calls.contains("/* via Stubs.P2 */"), "{calls}");
    let callers = run(&["callers", "Calc::Add"])?;
    assert!(
        callers.contains(&format!(
            "in {main} Xref.Obfuscated.Program::Main  call Xref.Obfuscated.Calc::Add /* via Stubs.P0 */"
        )),
        "{callers}"
    );
    // The delegate the stub invokes is made from the method in the static constructor.
    assert!(callers.contains("Xref.Obfuscated.Delegates::.cctor  ldftn Xref.Obfuscated.Calc::Add"), "{callers}");
    let print = run(&["callers", "Calc::Print"])?;
    assert!(print.ends_with("3 callers\n"), "{print}");
    Ok(())
}

#[test]
fn refs_finds_decryptor_calls_by_their_text() -> Result<(), Box<dyn Error>> {
    let main = method("Program::Main")?;
    let refs = run(&["refs", "connect failed"])?;
    assert!(
        refs.contains(&format!(
            "in {main} Xref.Obfuscated.Program::Main  call Xref.Obfuscated.Strings::S(14) /* decrypted \"connect failed\" */"
        )),
        "{refs}"
    );
    assert!(refs.ends_with("1 hits\n") && !refs.contains("not found"), "{refs}");
    let settings = run(&["refs", "settings"])?;
    assert!(settings.contains("Strings::U(6413) /* decrypted \"settings.json\" */"), "{settings}");
    Ok(())
}

#[test]
fn stats_says_the_assembly_looks_obfuscated() -> Result<(), Box<dyn Error>> {
    let stats = run(&["stats"])?;
    // The stubs over delegate fields are a sign only an obfuscator leaves; the few user strings
    // follow them.
    assert!(stats.contains("obfuscation: looks obfuscated: 4 proxy stubs over 3 delegate fields"), "{stats}");
    assert!(stats.contains("0 user strings for 33 methods") && stats.contains("3 calls decrypt"), "{stats}");
    assert!(
        stats.contains(
            "deobfuscation: 4 proxy stubs resolved, 3 decryptor calls decrypted by 2 decryptors, 5 constant static fields"
        ),
        "{stats}"
    );
    Ok(())
}
