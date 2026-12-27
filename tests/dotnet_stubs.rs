/*
 * xref — .NET proxy stubs behind a jump, delegates bound by token, and generated field names
 * Copyright (c) 2026 Alexander Panasenko
 *
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

#![allow(clippy::unwrap_used, clippy::expect_used)]

//! Proxies.il and Fields.cs in tests/fixtures/dotnet (#507, #514, #515).

use std::{error::Error, path::Path, process::Command};

fn run(binary: &str, args: &[&str]) -> Result<String, Box<dyn Error>> {
    let binary = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/dotnet").join(binary);
    let output = Command::new(env!("CARGO_BIN_EXE_xref")).arg("-b").arg(binary).args(args).output()?;
    assert!(output.status.success(), "{args:?}: {}", String::from_utf8_lossy(&output.stderr));
    Ok(String::from_utf8(output.stdout)?)
}

/// The address `sym` gives for the first name that ends with `name`.
fn address(binary: &str, name: &str) -> Result<String, Box<dyn Error>> {
    let sym = run(binary, &["sym", name])?;
    let line = sym.lines().find(|line| line.split("  ").nth(1).is_some_and(|found| found.trim().ends_with(name)));
    Ok(line.and_then(|line| line.split(' ').next()).ok_or_else(|| format!("no {name}: {sym}"))?.to_owned())
}

const PROXIES: &str = "Proxies.exe";
const FIELDS: &str = "Fields.exe";

#[test]
fn a_stub_behind_a_jump_over_dead_code_is_followed() -> Result<(), Box<dyn Error>> {
    let main = run(PROXIES, &["c", "0x402080"])?;
    assert!(main.contains("Console.WriteLine(Math.Max(2, 5) /* via Choose.Plain */);"), "{main}");
    assert!(main.contains("Console.WriteLine(Math.Max(3, 7) /* via Choose.Jumped */);"), "{main}");
    assert!(!main.contains("Choose.Jumped(3, 7, Choose.F0)"), "{main}");
    let calls = run(PROXIES, &["calls", "0x402080"])?;
    assert!(calls.contains("0x402099  IL_0018  call System.Math::Max /* via Choose.Jumped */"), "{calls}");
    assert!(!calls.contains("call Choose::Jumped"), "{calls}");
    let callers = run(PROXIES, &["callers", "System.Math::Max"])?;
    assert!(
        callers.contains("0x402099  in 0x402080 P::Main  call System.Math::Max /* via Choose.Jumped */"),
        "{callers}"
    );
    assert!(callers.contains("3 callers"), "{callers}");
    let stats = run(PROXIES, &["stats"])?;
    assert!(stats.contains("deobfuscation: 2 proxy stubs resolved"), "{stats}");
    // The stubs themselves still read as what they do.
    let stub = run(PROXIES, &["c", "0x402070"])?;
    assert!(stub.contains("return d.Invoke(a, b);"), "{stub}");
    Ok(())
}

#[test]
fn a_delegate_bound_with_resolve_method_names_its_target() -> Result<(), Box<dyn Error>> {
    let main = run(FIELDS, &["c", &address(FIELDS, "P::Main")?])?;
    assert!(main.contains("Calc.Add(2, 3) /* via Relay.Call */"), "{main}");
    assert!(!main.contains("Relay.Call(2, 3, Relay.F0)"), "{main}");
    let callers = run(FIELDS, &["callers", "Calc::Add"])?;
    assert!(callers.contains("P::Main  call Calc::Add /* via Relay.Call */"), "{callers}");
    assert!(!callers.contains("0 callers"), "{callers}");
    let stats = run(FIELDS, &["stats"])?;
    assert!(!stats.contains("its delegate field is not bound"), "{stats}");
    Ok(())
}

#[test]
fn a_field_a_getter_only_looks_into_keeps_its_name() -> Result<(), Box<dyn Error>> {
    for class in ["Shelf", "Rack"] {
        let fields = run(FIELDS, &["classes", "--fields", class])?;
        assert!(fields.contains("> items") || fields.contains(" items\n"), "{fields}");
        assert!(fields.contains(" owner\n"), "{fields}");
        assert!(!fields.contains("_count") && !fields.contains("_isMine"), "{fields}");
    }
    let put = run(FIELDS, &["c", &address(FIELDS, "Shelf<T>::Shelf_m0")?])?;
    assert!(put.contains("this.items.Add(x);") && put.contains("this.owner = who;"), "{put}");
    Ok(())
}
