/*
 * xref — .NET calls of a base class method, and async methods whose awaits are in a try
 * Copyright (c) 2026 Alexander Panasenko
 *
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

#![allow(clippy::unwrap_used, clippy::expect_used)]

//! BaseCalls.cs and AsyncTry.cs in tests/fixtures/dotnet (#502, #503, #504, #517).

use std::{error::Error, path::Path, process::Command};

fn run(binary: &str, args: &[&str]) -> Result<String, Box<dyn Error>> {
    let binary = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(binary);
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

/// What `c` prints for `name`, one space for each run of blanks.
fn listing(binary: &str, name: &str) -> Result<String, Box<dyn Error>> {
    let text = run(binary, &["c", &address(binary, name)?])?;
    Ok(text.split_whitespace().collect::<Vec<_>>().join(" "))
}

/// The body of `name` as `c` prints it, one space for each run of blanks.
fn body(binary: &str, name: &str) -> Result<String, Box<dyn Error>> {
    let text = listing(binary, name)?;
    let (_, body) = text.split_once("*/ ").ok_or("no header")?;
    let (_, body) = body.split_once("{ ").ok_or("no body")?;
    Ok(body.to_owned())
}

const CALLS: &str = "dotnet/BaseCalls.dll";
const ASYNC: &str = "dotnet/AsyncTry.dll";

#[test]
fn a_call_of_the_base_version_reads_as_base() -> Result<(), Box<dyn Error>> {
    for (name, wanted) in [
        ("Sale::Price", "return 0; } return base.Price(item); }"),
        ("Sale::get_Title", "return string.Concat(\"sale in the \", base.Title); }"),
        // A method that is not virtual but hidden with `new`.
        ("Sale::Open", "{ base.Open(); }"),
        ("Sale::Before", "{ return base.Price(item); }"),
        // `this` held in a temporary while the `?:` of the argument runs.
        ("Sale::Any", "return base.Price(t2); }"),
        ("Tag::ToString", "return string.Concat(\"a \", base.ToString()); }"),
        // A `callvirt` runs the override, and a call of an inherited method that is not hidden.
        ("Sale::Now", "{ return this.Price(item); }"),
        ("Sale::Shut", "{ this.Open(); }"),
    ] {
        let text = listing(CALLS, name)?;
        assert!(text.contains(wanted), "{name}: {text}");
    }
    for name in ["Sale::Price", "Sale::get_Title", "Sale::Open", "Sale::Before", "Sale::Any", "Tag::ToString"] {
        let text = body(CALLS, name)?;
        assert!(!text.contains("this.Price") && !text.contains("t1.Price"), "{name}: {text}");
        assert!(
            !text.contains("this.Title") && !text.contains("this.Open") && !text.contains("this.ToString"),
            "{text}"
        );
    }
    // A parameter named `base` is marked, so its call does not read as one of the base class.
    let of = listing(CALLS, "Sale::Of")?;
    assert!(of.contains("static int Of(Xref.Calls.Shop @base) { return @base.Price(\"gift\"); }"), "{of}");
    Ok(())
}

#[test]
fn a_loop_that_starts_with_a_try_tests_first() -> Result<(), Box<dyn Error>> {
    let wanted = "while (V_1.box.Count > 0) { try { V_2 = await V_1.Next(); V_1.Print(V_2); } \
                  catch (System.FormatException ex) { V_1.Print(\"skipped\"); } } V_1.Print(\"closed\"); }";
    for name in ["Loop.<Read>d__3::MoveNext", "Loop.<Late>d__4::MoveNext"] {
        let text = body(ASYNC, name)?;
        assert!(text.contains(wanted), "{name}: {text}");
        assert!(!text.contains("do {") && !text.contains("} while"), "{name}: {text}");
    }
    Ok(())
}

#[test]
fn a_loop_at_the_start_of_a_try_stays_in_it() -> Result<(), Box<dyn Error>> {
    let text = body(ASYNC, "Again.<Read>d__3::MoveNext")?;
    let wanted = "V_1 = this; try { do { V_2 = await V_1.Next(); V_1.Print(V_2); } while (V_1.box.Count > 0); \
                  } finally { V_1.Print(\"closed\"); } }";
    assert!(text.contains(wanted), "{text}");
    assert!(!text.contains("while (1)") && !text.contains("continue;"), "{text}");
    Ok(())
}

#[test]
fn two_awaits_in_a_try_read_back() -> Result<(), Box<dyn Error>> {
    let pair = "try { V_2 = await V_1.Next(); V_1.Print(V_2); V_2 = await V_1.Next(); V_1.Print(V_2); \
                } finally { V_1.Print(\"closed\"); } }";
    for (name, front) in [
        ("Pair.<Two>d__3::MoveNext", "V_1 = this; try {"),
        ("Pair.<OneAndTwo>d__4::MoveNext", "V_1 = this; V_2 = await V_1.Next(); V_1.Print(V_2); try {"),
    ] {
        let text = listing(ASYNC, name)?;
        assert!(!text.contains("not read back"), "{name}: {text}");
        let body = body(ASYNC, name)?;
        assert!(body.ends_with(&format!("{front} {}", &pair["try { ".len()..])), "{name}: {body}");
        assert!(!body.contains("skip_") && !body.contains("<>1__state") && !body.contains("V_0"), "{name}: {body}");
    }
    Ok(())
}
