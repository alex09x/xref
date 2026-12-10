/*
 * XRef — generated names for the members an obfuscator renamed, from their roles (#387)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::{error::Error, path::Path, process::Command};

/// `xref -b tests/fixtures/dotnet/FILE ARGS`.
fn run_on(file: &str, args: &[&str]) -> Result<String, Box<dyn Error>> {
    let binary = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/dotnet").join(file);
    let output = Command::new(env!("CARGO_BIN_EXE_xref")).arg("-b").arg(binary).args(args).output()?;
    assert!(output.status.success(), "{args:?}: {}", String::from_utf8_lossy(&output.stderr));
    Ok(String::from_utf8(output.stdout)?)
}

/// `Obfuscated.dll`, built by `build_obfuscated.sh` from `Obfuscated.cs`, whose `Vault` class
/// holds the renamed members.
fn run(args: &[&str]) -> Result<String, Box<dyn Error>> {
    run_on("Obfuscated.dll", args)
}

/// The `sym` line of the method `Type::name`.
fn sym_line(name: &str) -> Result<String, Box<dyn Error>> {
    let sym = run(&["sym", name])?;
    Ok(sym.lines().find(|line| line.contains(&format!("{name}  "))).unwrap_or_default().to_owned())
}

#[test]
fn sym_lists_generated_names_and_finds_both_names() -> Result<(), Box<dyn Error>> {
    let setter = sym_line("Vault::set_Price")?;
    assert!(setter.ends_with("void set_Price(int value)  generated (was KillCentralProvider)"), "{setter}");
    // The obfuscated name finds the same method.
    let by_old = run(&["sym", "KillCentralProvider"])?;
    assert!(by_old.contains("Xref.Obfuscated.Vault::set_Price  ") && by_old.ends_with("1 symbols\n"), "{by_old}");
    for (name, was) in [
        ("Vault::add_Vault_e0", "WatchQuietLantern"),
        ("Vault::remove_Vault_e0", "DropQuietLantern"),
        ("Vault::Vault_m0", "MeasureSilverOrchard"),
        ("Vault::Vault_m1", "FoldAmberRiver"),
        ("Ledger::Ledger_m0", "CountFrostedBell"),
    ] {
        let line = sym_line(name)?;
        assert!(line.ends_with(&format!("generated (was {was})")), "{name}: {line}");
    }
    // A public method, the getters, the overrides and the constructor keep their names.
    for name in ["Vault::Total", "Vault::get_Price", "Vault::GetHashCode", "Ledger::GetHashCode", "Vault::.ctor"] {
        let line = sym_line(name)?;
        assert!(!line.is_empty() && !line.contains("generated"), "{name}: {line}");
    }
    Ok(())
}

#[test]
fn classes_marks_generated_fields_and_methods() -> Result<(), Box<dyn Error>> {
    let classes = run(&["classes", "Vault", "--fields", "--methods"])?;
    assert!(classes.contains("int <Price>k__BackingField  generated (was ReceiveLogicalExplorer)"), "{classes}");
    assert!(classes.contains("int _weight  generated (was ShallowMarbleHarbor)"), "{classes}");
    // No rule names the delegate field: it keeps its name.
    assert!(classes.contains("System.EventHandler BrightCanyonSignal\n"), "{classes}");
    assert!(classes.contains("void add_Vault_e0(System.EventHandler value)  generated (was WatchQuietLantern)"));
    assert!(classes.contains("int Total(int count)\n"), "{classes}");
    Ok(())
}

#[test]
fn c_prints_generated_names_and_lists_them_in_the_header() -> Result<(), Box<dyn Error>> {
    let total = sym_line("Vault::Total")?;
    let at = total.split_whitespace().next().unwrap_or_default();
    let c = run(&["c", at])?;
    assert!(
        c.contains(
            " *   generated names: set_Price (was KillCentralProvider), add_Vault_e0 (was WatchQuietLantern), \
             remove_Vault_e0 (was DropQuietLantern), Vault_m1 (was FoldAmberRiver), \
             _weight (was ShallowMarbleHarbor), Vault_m0 (was MeasureSilverOrchard), \
             Ledger_m0 (was CountFrostedBell)\n"
        ),
        "{c}"
    );
    // Inside the code the names print plainly: the setter reads as the property it sets.
    assert!(c.contains("    this.Price = count;\n") && c.contains("this.add_Vault_e0(null);"), "{c}");
    assert!(c.contains("this._weight = Vault.Vault_m1(count);") && c.contains("this.Vault_m0(count)"), "{c}");
    let setter = sym_line("Vault::set_Price")?;
    let c = run(&["c", setter.split_whitespace().next().unwrap_or_default()])?;
    assert!(
        c.contains(
            "generated names: set_Price (was KillCentralProvider), <Price>k__BackingField (was ReceiveLogicalExplorer)"
        ),
        "{c}"
    );
    let func = run(&["func", setter.split_whitespace().next().unwrap_or_default()])?;
    assert!(
        func.contains("Vault::set_Price  token ") && func.contains("generated (was KillCentralProvider)"),
        "{func}"
    );
    Ok(())
}

#[test]
fn stats_counts_generated_names() -> Result<(), Box<dyn Error>> {
    let stats = run(&["stats"])?;
    let line = stats.lines().find(|line| line.starts_with("deobfuscation: ") && line.contains("proxy stubs"));
    assert!(
        line.is_some_and(|line| line.ends_with("generated names") && !line.ends_with(" 0 generated names")),
        "{stats}"
    );
    Ok(())
}

#[test]
fn an_assembly_that_does_not_look_obfuscated_gets_no_generated_names() -> Result<(), Box<dyn Error>> {
    let stats = run_on("Shapes.dll", &["stats"])?;
    assert!(stats.contains("obfuscation: no signs") && !stats.contains("generated names"), "{stats}");
    let classes = run_on("Shapes.dll", &["classes", "--fields", "--methods"])?;
    assert!(!classes.contains("generated"), "{classes}");
    let sym = run_on("Shapes.dll", &["sym", "::"])?;
    assert!(sym.lines().count() > 1 && !sym.contains("generated"), "{sym}");
    Ok(())
}
