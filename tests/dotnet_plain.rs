/*
 * XRef — a clean .NET assembly keeps its names and its calls, with and without its PDB
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::{
    error::Error,
    path::{Path, PathBuf},
    process::Command,
};

/// `tests/fixtures/dotnet/NAME`, built by `build_plain.sh` from `Plain.cs`.
fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/dotnet").join(name)
}

/// A copy of the fixture `name` in a directory of its own, without the PDB next to it.
fn alone(name: &str) -> Result<(tempfile::TempDir, PathBuf), Box<dyn Error>> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join(name);
    std::fs::copy(fixture(name), &path)?;
    Ok((dir, path))
}

/// `xref -b BINARY ARGS`.
fn run(binary: &Path, args: &[&str]) -> Result<String, Box<dyn Error>> {
    let output = Command::new(env!("CARGO_BIN_EXE_xref")).arg("-b").arg(binary).args(args).output()?;
    assert!(output.status.success(), "{args:?}: {}", String::from_utf8_lossy(&output.stderr));
    Ok(String::from_utf8(output.stdout)?)
}

/// `c` of the method `Type::name`, found with `sym`.
fn c_of(binary: &Path, name: &str) -> Result<String, Box<dyn Error>> {
    let sym = run(binary, &["sym", name])?;
    let line = sym.lines().find(|line| line.starts_with("0x")).unwrap_or_default();
    let address = line.split_whitespace().next().unwrap_or_default();
    assert!(!address.is_empty(), "no {name}: {sym}");
    run(binary, &["c", address])
}

#[test]
fn a_clean_assembly_keeps_its_names_and_calls_without_its_pdb() -> Result<(), Box<dyn Error>> {
    let (_dir, plain) = alone("Plain.dll")?;
    // Methods that only call another and five delegate types occur in clean code: they are
    // listed, and nothing is renamed, followed or decrypted for them.
    let stats = run(&plain, &["stats"])?;
    assert!(stats.contains("obfuscation: no sign only an obfuscator leaves; weaker signs:"), "{stats}");
    assert!(stats.contains("methods that only pass their arguments to another"), "{stats}");
    assert!(!stats.contains("generated names"), "{stats}");
    let sym = run(&plain, &["sym", "Program::"])?;
    assert!(sym.contains("Xref.Plain.Program::Go  ") && !sym.contains("generated"), "{sym}");
    let main = c_of(&plain, "Program::Main")?;
    assert!(main.contains("Program.Go()") && !main.contains("Quick.Disable") && !main.contains("/* via"), "{main}");
    // A plain lookup of a string by an integer stays a call.
    assert!(main.contains("Labels.Name(1)") && !main.contains("/* decrypted */"), "{main}");
    Ok(())
}

#[test]
fn an_obfuscator_sign_renames_unless_the_pdb_gives_the_real_names() -> Result<(), Box<dyn Error>> {
    // PlainMarked.dll has a <Module>{GUID} type, which only an obfuscator adds.
    let (_dir, marked) = alone("PlainMarked.dll")?;
    let stats = run(&marked, &["stats"])?;
    assert!(stats.contains("obfuscation: looks obfuscated: 1 <Module>{GUID} types"), "{stats}");
    let sym = run(&marked, &["sym", "Go"])?;
    assert!(sym.contains("generated (was Go)"), "{sym}");
    // With PlainMarked.pdb next to it, the names are the real ones.
    let with_pdb = fixture("PlainMarked.dll");
    let sym = run(&with_pdb, &["sym", "Program::"])?;
    assert!(sym.contains("Xref.Plain.Program::Go  ") && !sym.contains("generated"), "{sym}");
    let stats = run(&with_pdb, &["stats"])?;
    assert!(stats.contains(", 0 generated names"), "{stats}");
    Ok(())
}

#[test]
fn constants_read_as_bools_enum_members_and_library_properties() -> Result<(), Box<dyn Error>> {
    let plain = fixture("Plain.dll");
    // A static property of a library type, set to a library enum's member; a bool field.
    let main = c_of(&plain, "Program::Main")?;
    assert!(main.contains("Console.ForegroundColor = ConsoleColor.Green;"), "{main}");
    assert!(main.contains("Logger.CanWriteToConsole = true;"), "{main}");
    // A member of the assembly's own enum passed to a parameter of that type.
    let ctor = c_of(&plain, "Bot::.ctor")?;
    assert!(ctor.contains("Send(Command.Stop)"), "{ctor}");
    // A generic instance's parameter: `T` of `List<Command>::Add` is `Command`.
    assert!(ctor.contains("Add(Command.Start)") && ctor.contains("Add(Command.Status)"), "{ctor}");
    Ok(())
}
