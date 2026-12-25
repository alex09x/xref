/*
 * XRef — a .NET app shaped like a commercial protector's runtime: encrypted strings and libraries (#412, #414)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::{error::Error, path::Path, process::Command};

/// `tests/fixtures/dotnet/Protector.dll`, built by `build_protector.sh` from `Protector.cs` and
/// `ProtectorLibraries.cs`, or one of its members as `Protector.dll!NAME`.
fn run(target: &str, args: &[&str]) -> Result<String, Box<dyn Error>> {
    let binary = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/dotnet").join(target);
    // Each run recovers for itself, never from what an earlier one kept on disk.
    let output = Command::new(env!("CARGO_BIN_EXE_xref"))
        .env("XREF_NO_RESULT_CACHE", "1")
        .arg("-b")
        .arg(binary)
        .args(args)
        .output()?;
    assert!(output.status.success(), "{args:?}: {}", String::from_utf8_lossy(&output.stderr));
    Ok(String::from_utf8(output.stdout)?)
}

/// The address of the method `Type::name` from `sym`.
fn method(target: &str, name: &str) -> Result<String, Box<dyn Error>> {
    let sym = run(target, &["sym", name])?;
    let line = sym.lines().find(|line| line.contains(&format!("{name} "))).unwrap_or_default();
    Ok(line.split_whitespace().next().unwrap_or_default().to_owned())
}

#[test]
fn stats_decrypts_every_string_and_recovers_both_libraries() -> Result<(), Box<dyn Error>> {
    let stats = run("Protector.dll", &["stats"])?;
    // One call in Main and ten in the handler, every key `K ^ Holder.Shift` (#414).
    assert!(stats.contains("11 decryptor calls decrypted by 1 decryptors"), "{stats}");
    // The private handler reads under its generated name.
    let line = stats.lines().find(|line| line.starts_with("embedded assemblies")).unwrap_or_default();
    assert!(
        line.contains("2 recovered through the AssemblyResolve handler Xref.Protector.Resolver::Resolver_m1"),
        "{stats}"
    );
    // Abacus through Assembly.Load, Compass through a temporary file and Assembly.LoadFile.
    assert!(line.contains("Abacus (res.ELuJ4bD0jeEV3wgLTbHzxg==.win.x64, "), "{stats}");
    assert!(line.contains("Compass (res.d/Xuv6seGCQlswKPxAeBsw==.win.x64, "), "{stats}");
    Ok(())
}

#[test]
fn c_prints_the_decrypted_literal() -> Result<(), Box<dyn Error>> {
    let main = run("Protector.dll", &["c", &method("Protector.dll", "Program::Main")?])?;
    assert!(main.contains("\"Hello from the protected app\" /* decrypted */"), "{main}");
    Ok(())
}

#[test]
fn a_member_opens_as_a_target() -> Result<(), Box<dyn Error>> {
    let abacus = run("Protector.dll!Abacus", &["sym", "Counter"])?;
    assert!(abacus.contains("Xref.Abacus.Counter::Add") && abacus.contains("Xref.Abacus.Counter::Reset"), "{abacus}");
    let compass = run("Protector.dll!Compass", &["sym", "Bearing"])?;
    assert!(compass.contains("Xref.Compass.Bearing::Turn"), "{compass}");
    let members = run("Protector.dll", &["members"])?;
    assert!(members.contains("-b Protector.dll!Abacus") && members.contains("3 members, 2 recovered"), "{members}");
    Ok(())
}

#[test]
fn a_reference_without_a_resource_says_where_the_run_stopped() -> Result<(), Box<dyn Error>> {
    let stats = run("Protector.dll", &["stats"])?;
    let line = stats.lines().find(|line| line.contains("embedded assembly Beacon not recovered")).unwrap_or_default();
    assert!(line.contains("no resource res.") && line.contains(".win.x64"), "{stats}");
    assert!(line.contains("the run stopped in Xref.Protector.Resolver::Resolver_m1 at IL_"), "{stats}");
    Ok(())
}
