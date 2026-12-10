/*
 * XRef — a .NET assembly whose delegate map is decrypted from a resource at run time (#371)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::{error::Error, path::Path, process::Command};

/// `tests/fixtures/dotnet/RuntimeMap.dll`, built by `build_runtime_map.sh` from `RuntimeMap.cs`.
fn run(args: &[&str]) -> Result<String, Box<dyn Error>> {
    let binary = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/dotnet/RuntimeMap.dll");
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
fn callers_find_targets_through_stubs_taking_the_delegate_last() -> Result<(), Box<dyn Error>> {
    let compute = method("Program::Compute")?;
    let sum = run(&["callers", "Work::Sum"])?;
    assert!(
        sum.contains(&format!(
            "in {compute} Xref.RuntimeMap.Program::Compute  call Xref.RuntimeMap.Work::Sum /* via Stubs.S0 */"
        )),
        "{sum}"
    );
    // The other call of the same stub passes another field, which stands for another method.
    assert!(sum.ends_with("1 callers\n"), "{sum}");
    let diff = run(&["callers", "Work::Diff"])?;
    assert!(diff.contains("call Xref.RuntimeMap.Work::Diff /* via Stubs.S0 */") && diff.ends_with("1 callers\n"));
    let bump = run(&["callers", "Meter::Bump"])?;
    assert!(bump.contains("Program::Report  call Xref.RuntimeMap.Meter::Bump /* via Stubs.S3 */"), "{bump}");
    let calls = run(&["calls", &compute])?;
    assert!(calls.contains("call Xref.RuntimeMap.Work::Sum (") && calls.contains("/* via Stubs.S0 */"), "{calls}");
    assert!(calls.contains("call Xref.RuntimeMap.Work::Diff ("), "{calls}");
    Ok(())
}

#[test]
fn c_names_the_targets_and_decrypts_strings_with_struct_keys() -> Result<(), Box<dyn Error>> {
    let compute = run(&["c", &method("Program::Compute")?])?;
    assert!(compute.contains("Work.Sum(x, 3) /* via Stubs.S0 */"), "{compute}");
    assert!(compute.contains("Work.Diff(") && compute.contains("/* via Stubs.S0 */"), "{compute}");
    let report = run(&["c", &method("Program::Report")?])?;
    assert!(
        report.contains("Work.Show(Strings.Text(10) /* via Stubs.S2 */ /* \"map loaded\" */) /* via Stubs.S1 */;"),
        "{report}"
    );
    assert!(report.contains("Strings.Text(2572) /* via Stubs.S2 */ /* \"meter bumped\" */"), "{report}");
    assert!(report.contains("Meter.Bump(meter, 2) /* via Stubs.S3 */;"), "{report}");
    Ok(())
}

#[test]
fn refs_finds_strings_decrypted_through_stubs() -> Result<(), Box<dyn Error>> {
    let refs = run(&["refs", "meter bumped"])?;
    assert!(refs.contains("call Xref.RuntimeMap.Strings::Text(2572) /* decrypted \"meter bumped\" */"), "{refs}");
    Ok(())
}

#[test]
fn stats_counts_the_resource_map() -> Result<(), Box<dyn Error>> {
    let stats = run(&["stats"])?;
    assert!(stats.contains("5 delegate fields mapped at run time from a resource"), "{stats}");
    assert!(
        stats.contains("deobfuscation: 4 proxy stubs resolved, 2 decryptor calls decrypted by 1 decryptors"),
        "{stats}"
    );
    assert!(
        stats.contains("deobfuscation: 5 delegate fields read from a resource map, 2 constant struct fields"),
        "{stats}"
    );
    Ok(())
}
