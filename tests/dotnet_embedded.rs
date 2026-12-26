/*
 * XRef — a .NET app whose libraries an AssemblyResolve handler loads from encrypted resources (#412)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::{error::Error, path::Path, process::Command};

/// `tests/fixtures/dotnet/Embedded.dll`, built by `build_embedded.sh` from `Embedded.cs` and
/// `EmbeddedLibraries.cs`, or one of its members as `Embedded.dll!NAME`.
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
fn stats_lists_the_assemblies_the_handler_loads_and_the_one_it_cannot() -> Result<(), Box<dyn Error>> {
    let stats = run("Embedded.dll", &["stats"])?;
    let line = stats.lines().find(|line| line.starts_with("embedded assemblies")).unwrap_or_default();
    assert!(line.contains("3 recovered through the AssemblyResolve handler Xref.Embedded.Loader::Resolve"), "{stats}");
    assert!(line.contains("Ledger (asm.Clm2hDPE+u17T1Q8Tu5NWFotW8w=, "), "{stats}");
    assert!(line.contains("Routing (asm.iOakQ4nz3FY8WJWpv43ZjYbSXvY=, "), "{stats}");
    assert!(stats.contains("embedded assembly Spare not recovered: no resource asm."), "{stats}");
    // The framework's references are not looked up.
    assert!(!stats.contains("System.Runtime not recovered"), "{stats}");
    Ok(())
}

#[test]
fn members_lists_each_with_its_resource_size_and_target() -> Result<(), Box<dyn Error>> {
    let members = run("Embedded.dll", &["members"])?;
    assert!(members.contains("Ledger  resource asm.Clm2hDPE+u17T1Q8Tu5NWFotW8w=  "), "{members}");
    assert!(members.contains("-b Embedded.dll!Ledger"), "{members}");
    assert!(members.contains("-b Embedded.dll!Routing"), "{members}");
    assert!(
        members.contains("Spare  resource asm.") && members.contains("not recovered: no resource asm."),
        "{members}"
    );
    assert!(members.contains("4 members, 3 recovered"), "{members}");
    Ok(())
}

#[test]
fn a_member_opens_as_a_target() -> Result<(), Box<dyn Error>> {
    // Ledger came through the XOR stream subclass, Routing through AES in a CryptoStream.
    let sym = run("Embedded.dll!Ledger", &["sym", "Book"])?;
    assert!(sym.contains("Xref.Ledger.Book::Post") && sym.contains("Xref.Ledger.Book::Largest"), "{sym}");
    let post = run("Embedded.dll!Ledger", &["c", &method("Embedded.dll!Ledger", "Book::Post")?])?;
    assert!(post.contains("Add(entry)"), "{post}");
    let routing = run("Embedded.dll!Routing.dll", &["sym", "Planner"])?;
    assert!(routing.contains("Xref.Routing.Planner::Hops"), "{routing}");
    let stats = run("Embedded.dll!Routing", &["stats"])?;
    assert!(stats.contains("assembly Routing 1.0.0.0"), "{stats}");
    // Only Routing references Weights: the main assembly does not name it.
    let weights = run("Embedded.dll!Weights", &["sym", "Table"])?;
    assert!(weights.contains("Xref.Weights.Table::get_PerHop"), "{weights}");
    Ok(())
}

#[test]
fn a_member_without_bytes_says_why() -> Result<(), Box<dyn Error>> {
    let binary = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/dotnet/Embedded.dll!Spare");
    let output = Command::new(env!("CARGO_BIN_EXE_xref")).arg("-b").arg(binary).arg("stats").output()?;
    assert!(!output.status.success());
    let error = String::from_utf8_lossy(&output.stderr);
    assert!(error.contains("Embedded.dll!Spare: not recovered: no resource asm."), "{error}");
    Ok(())
}
