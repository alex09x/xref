/*
 * XRef — a .NET app whose libraries sit in a packed container served through ResourceResolve (#412)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::{error::Error, path::Path, process::Command};

/// `tests/fixtures/dotnet/Packed.dll`, built by `build_packed.sh` from `Packed.cs` and
/// `PackedLibraries.cs`, or one of its members as `Packed.dll!NAME`.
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

#[test]
fn members_lists_both_libraries_from_the_container() -> Result<(), Box<dyn Error>> {
    let members = run("Packed.dll", &["members"])?;
    assert!(members.contains("-b Packed.dll!Lathe") && members.contains("-b Packed.dll!Prism"), "{members}");
    assert!(members.contains("3 members, 2 recovered"), "{members}");
    Ok(())
}

#[test]
fn a_member_from_the_container_opens_as_a_target() -> Result<(), Box<dyn Error>> {
    let lathe = run("Packed.dll!Lathe", &["sym", "Spindle"])?;
    assert!(lathe.contains("Xref.Lathe.Spindle::Turn") && lathe.contains("Xref.Lathe.Spindle::Stop"), "{lathe}");
    let prism = run("Packed.dll!Prism", &["sym", "Beam"])?;
    assert!(prism.contains("Xref.Prism.Beam::Split"), "{prism}");
    Ok(())
}

#[test]
fn a_reference_the_container_lacks_names_the_handler_and_where_the_run_stopped() -> Result<(), Box<dyn Error>> {
    let stats = run("Packed.dll", &["stats"])?;
    let line = stats.lines().find(|line| line.starts_with("embedded assemblies")).unwrap_or_default();
    assert!(line.contains("2 recovered through the AssemblyResolve handler Xref.Packed.Loader::Find"), "{stats}");
    let line = stats.lines().find(|line| line.contains("embedded assembly Quill not recovered")).unwrap_or_default();
    assert!(line.contains("no resource lib.bKyeSONHY37+itUet4kd/g=="), "{stats}");
    // The handler, what it did instead (here: returned no container), and that it did not serve it.
    assert!(
        line.contains("the ResourceResolve handler Xref.Packed.Vault::Serve (it returned no container)"),
        "{stats}"
    );
    assert!(line.contains("did not serve it"), "{stats}");
    assert!(line.contains("the run stopped in Xref.Packed."), "{stats}");
    Ok(())
}
