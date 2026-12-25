/*
 * XRef — the members of a .NET single-file bundle are listed and open as assemblies (#411)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::{
    error::Error,
    ffi::OsString,
    path::{Path, PathBuf},
    process::{Command, Output},
};

const SIGNATURE: [u8; 32] = [
    0x8b, 0x12, 0x02, 0xb9, 0x6a, 0x61, 0x20, 0x38, 0x72, 0x7b, 0x93, 0x02, 0x14, 0xd7, 0xa0, 0x32, 0x13, 0xf5, 0xb9,
    0xe6, 0xef, 0xae, 0x33, 0x18, 0xee, 0x3b, 0x2d, 0xce, 0x24, 0xb3, 0x6a, 0xae,
];

fn fixture(path: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(path)
}

fn xref(binary: impl Into<OsString>, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_xref")).arg("-b").arg(binary.into()).args(args).output().unwrap()
}

/// `xref -b BINARY ARGS`, which must succeed.
fn run(binary: impl Into<OsString>, args: &[&str]) -> Result<String, Box<dyn Error>> {
    let output = xref(binary, args);
    assert!(output.status.success(), "{args:?}: {}", String::from_utf8_lossy(&output.stderr));
    Ok(String::from_utf8(output.stdout)?)
}

/// `APP!MEMBER`.
fn member(app: &Path, name: &str) -> OsString {
    let mut path = app.as_os_str().to_owned();
    path.push("!");
    path.push(name);
    path
}

/// A string with a 7-bit encoded length prefix.
fn string(out: &mut Vec<u8>, text: &str) {
    let mut length = text.len();
    while length >= 0x80 {
        out.push(u8::try_from(length & 0x7f).unwrap() | 0x80);
        length >>= 7;
    }
    out.push(u8::try_from(length).unwrap());
    out.extend_from_slice(text.as_bytes());
}

/// The native PE fixture with Plain.dll and a runtimeconfig json appended deflated, a version 6
/// manifest, and the signature preceded by `header` (the manifest's offset unless given).
fn compressed_bundle(dir: &Path, header: Option<u64>) -> Result<(PathBuf, usize, usize), Box<dyn Error>> {
    let mut data = std::fs::read(fixture("pe/app.exe"))?;
    let plain = std::fs::read(fixture("dotnet/Plain.dll"))?;
    let config = br#"{"runtimeOptions":{"tfm":"net7.0"}}"#.to_vec();
    let mut entries = Vec::new();
    for (name, kind, bytes) in [("Plain.dll", 1u8, &plain), ("Plain.runtimeconfig.json", 4, &config)] {
        let deflated = miniz_oxide::deflate::compress_to_vec(bytes, 6);
        entries.push((name, kind, data.len(), bytes.len(), deflated.len()));
        data.extend_from_slice(&deflated);
    }
    let manifest = data.len();
    data.extend_from_slice(&6u32.to_le_bytes());
    data.extend_from_slice(&0u32.to_le_bytes());
    data.extend_from_slice(&2i32.to_le_bytes());
    string(&mut data, "test-bundle");
    let config_entry = entries[1];
    for value in [0, 0, config_entry.2, config_entry.4, 0] {
        data.extend_from_slice(&(value as u64).to_le_bytes());
    }
    for (name, kind, offset, size, compressed) in &entries {
        for value in [*offset, *size, *compressed] {
            data.extend_from_slice(&(value as u64).to_le_bytes());
        }
        data.push(*kind);
        string(&mut data, name);
    }
    data.extend_from_slice(&header.unwrap_or(manifest as u64).to_le_bytes());
    data.extend_from_slice(&SIGNATURE);
    let path = dir.join(if header.is_some() { "broken.exe" } else { "bundled.exe" });
    std::fs::write(&path, &data)?;
    Ok((path, plain.len(), entries[0].4))
}

/// The `c` of the method `name` in `binary`, found with `sym`.
fn c_of(binary: &OsString, name: &str) -> Result<(String, String), Box<dyn Error>> {
    let sym = run(binary, &["sym", name])?;
    let line = sym.lines().find(|line| line.starts_with("0x")).unwrap_or_default();
    let address = line.split_whitespace().next().unwrap_or_default().to_owned();
    assert!(!address.is_empty(), "no {name}: {sym}");
    Ok((sym, run(binary, &["c", &address])?))
}

#[test]
fn a_published_single_file_app_lists_its_members_and_opens_its_assembly() -> Result<(), Box<dyn Error>> {
    let app = fixture("dotnet/Greeter");
    let members = run(&app, &["members"])?;
    assert!(members.starts_with("bundle 6.0 id "), "{members}");
    let line = |name: &str| members.lines().find(|line| line.starts_with(name)).unwrap_or_default().to_owned();
    let words = |name: &str| line(name).split_whitespace().map(str::to_owned).collect::<Vec<_>>();
    assert_eq!(words("Greeter.dll"), ["Greeter.dll", "assembly", "4096", "stored"], "{members}");
    assert_eq!(words("Greeter.deps.json"), ["Greeter.deps.json", "deps-json", "447", "stored"], "{members}");
    assert_eq!(
        words("Greeter.runtimeconfig.json"),
        ["Greeter.runtimeconfig.json", "runtimeconfig-json", "242", "stored"],
        "{members}"
    );
    let assembly = member(&app, "Greeter.dll");
    let (sym, main) = c_of(&assembly, "Program::Main")?;
    assert!(sym.contains("Xref.Greeter.Program::Main"), "{sym}");
    assert!(main.contains("Program.Greeting(") && main.contains("Console.WriteLine("), "{main}");
    Ok(())
}

#[test]
fn a_deflated_member_reads_as_the_plain_assembly() -> Result<(), Box<dyn Error>> {
    let dir = tempfile::tempdir()?;
    let (app, plain_size, deflated) = compressed_bundle(dir.path(), None)?;
    let members = run(&app, &["members"])?;
    assert!(members.starts_with("bundle 6.0 id test-bundle, 2 members"), "{members}");
    let words: Vec<Vec<&str>> = members.lines().skip(1).map(|line| line.split_whitespace().collect()).collect();
    assert_eq!(words[0], ["Plain.dll", "assembly", &plain_size.to_string(), "deflate", &deflated.to_string()]);
    assert_eq!(words[1][..2], ["Plain.runtimeconfig.json", "runtimeconfig-json"]);
    // The outer apphost still loads as the native image it is.
    let stats = run(&app, &["stats"])?;
    assert_ne!(stats, "");
    // The member prints what the plain assembly prints.
    // A copy of Plain.dll without the PDB next to it: a member has none either.
    let plain: OsString = dir.path().join("Plain.dll").into();
    std::fs::copy(fixture("dotnet/Plain.dll"), &plain)?;
    let inside = member(&app, "Plain.dll");
    for name in ["Program::Main", "Bot::.ctor"] {
        assert_eq!(c_of(&inside, name)?, c_of(&plain, name)?, "{name}");
    }
    // `--out` writes the members inflated.
    let files = dir.path().join("members");
    let written = run(&app, &["members", "--out", files.to_str().unwrap_or_default()])?;
    let path = files.join("Plain.dll");
    assert!(written.contains(&format!("deflate {deflated}  {}", path.display())), "{written}");
    assert_eq!(std::fs::read(path)?, std::fs::read(&plain)?);
    let missing = xref(member(&app, "Other.dll"), &["stats"]);
    assert!(!missing.status.success());
    assert!(String::from_utf8_lossy(&missing.stderr).contains("no member Other.dll"));
    Ok(())
}

#[test]
fn a_header_offset_past_the_file_is_a_malformed_bundle() -> Result<(), Box<dyn Error>> {
    let dir = tempfile::tempdir()?;
    let (app, _, _) = compressed_bundle(dir.path(), Some(1 << 40))?;
    for target in [app.clone().into_os_string(), member(&app, "Plain.dll")] {
        let args: &[&str] = if target == app.as_os_str() { &["members"] } else { &["stats"] };
        let output = xref(&target, args);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(!output.status.success(), "{stderr}");
        assert!(stderr.contains("malformed .NET bundle: header offset") && !stderr.contains("panicked"), "{stderr}");
    }
    Ok(())
}
