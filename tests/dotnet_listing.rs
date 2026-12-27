/*
 * xref — .NET listings that said something false or took a detour through a label
 * Copyright (c) 2026 Alexander Panasenko
 *
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

#![allow(clippy::unwrap_used, clippy::expect_used)]

//! tests/fixtures/dotnet/Listing.cs has the programs of #505, #506, #516, #518 and #519; Fixed.il
//! has tests on fields an obfuscator fixed (#518).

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

/// The body of `name` as `c` prints it, one space for each run of blanks.
fn body(binary: &str, name: &str) -> Result<String, Box<dyn Error>> {
    let text = run(binary, &["c", &address(binary, name)?])?;
    let (_, body) = text.split_once("{\n").ok_or("no body")?;
    Ok(body.split_whitespace().collect::<Vec<_>>().join(" "))
}

const LISTING: &str = "dotnet/Listing.dll";

#[test]
fn a_static_field_set_on_one_way_only_is_no_constant() -> Result<(), Box<dyn Error>> {
    let open = body(LISTING, "Shop::Open")?;
    assert!(open.starts_with("if (Settings.Loud) { Console.WriteLine(\"ding\"); }"), "{open}");
    assert!(!open.contains("if (1)"), "{open}");
    let free = body(LISTING, "Shop::Free")?;
    assert!(free.contains("return (Settings.Places - guests);") && !free.contains("10"), "{free}");
    // A field its static constructor sets on every way stays a constant.
    let run = body(LISTING, "Flat::Run")?;
    assert!(run.contains("4711") && !run.contains("Key.Full"), "{run}");
    Ok(())
}

#[test]
fn a_null_coalescing_before_a_member_index_comparison_or_cast_keeps_its_brackets() -> Result<(), Box<dyn Error>> {
    let count = body(LISTING, "Words::Count")?;
    assert!(count.contains("(V_0 ?? (V_0 = new List<string>())).Add(V_3);"), "{count}");
    assert!(!count.contains("V_0 ?? (V_0 = new List<string>()).Add"), "{count}");
    for (name, expected) in [
        ("Words::Mark", "return (Words.marks ?? (Words.marks = new int[4]))[i];"),
        ("Words::IsLast", "return ((Words.last ?? (Words.last = new object())) == o);"),
        ("Words::Last", "return ((string)(Words.last ?? (Words.last = Console.ReadLine())));"),
    ] {
        let text = body(LISTING, name)?;
        assert!(text.contains(expected), "{name}: {text}");
    }
    Ok(())
}

#[test]
fn a_test_on_a_fixed_field_keeps_only_the_arm_that_runs() -> Result<(), Box<dyn Error>> {
    let run = body("dotnet/Fixed.dll", "Fixed::Fixed_m1")?;
    assert!(run.contains("Fixed.Fixed_m0(\"A\"); Fixed.Fixed_m0(\"B\");"), "{run}");
    assert!(!run.contains("never") && !run.contains("4711"), "{run}");
    // A field set on one way only keeps its test.
    assert!(run.contains("if (Key.Some) { Fixed.Fixed_m0(\"maybe\"); }"), "{run}");
    // A clean assembly keeps the test.
    let clean = body(LISTING, "Flat::Run")?;
    assert!(clean.contains("if (!4711) { V_0 = 3; }") && clean.contains("if (4711) { V_0 = 2; }"), "{clean}");
    Ok(())
}

#[test]
fn a_continue_or_return_in_a_nested_try_stands_where_the_source_has_it() -> Result<(), Box<dyn Error>> {
    let weigh = body(LISTING, "Scale::Weigh")?;
    assert!(weigh.contains("Scale.Print(\"no number\"); continue; }"), "{weigh}");
    assert!(!weigh.contains("goto") && !weigh.contains("_end"), "{weigh}");
    let once = body(LISTING, "Scale::Once")?;
    let expected = "try { if (string.op_Equality(s, \"\")) { return; } V_0 = int.Parse(s); \
                    Scale.Print(string.Concat(\"weight \", V_0.ToString())); } catch (System.FormatException ex) { \
                    Scale.Print(\"no number\"); return; }";
    assert!(once.contains(expected), "{once}");
    assert!(!once.contains("goto") && !once.contains("_end"), "{once}");
    assert!(once.contains("} finally { Scale.Print(\"next\"); } Scale.Print(\"done\");"), "{once}");
    Ok(())
}

#[test]
fn a_switch_case_that_does_nothing_prints_break() -> Result<(), Box<dyn Error>> {
    let weigh = body(LISTING, "Post::Weigh")?;
    assert!(weigh.contains("Post.Print(\"parcel\"); break; default: break; } Post.Print(\"next\");"), "{weigh}");
    let sort = body(LISTING, "Post::Sort")?;
    assert!(sort.contains("case 2:default: break; case 3:"), "{sort}");
    for text in [&weigh, &sort] {
        assert!(!text.contains("goto") && !text.contains("IL_"), "{text}");
    }
    // A default that returns stays.
    let run = body(LISTING, "Flat::Run")?;
    assert!(run.contains("default: return;"), "{run}");
    Ok(())
}
