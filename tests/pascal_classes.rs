/*
 * xref — Free Pascal classes: published fields, generic classes, constructors, wide accesses
 * Copyright (c) 2026 Alexander Panasenko
 *
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

#![allow(clippy::unwrap_used, clippy::expect_used)]

//! forms.s, generics.s, created.s and wide.s in tests/fixtures/pascal (#458, #462, #469, #474).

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

#[test]
fn a_published_field_has_its_own_class_and_is_listed_once() -> Result<(), Box<dyn Error>> {
    let classes = run("pascal/forms.x86_64.elf", &["classes", "--fields"])?;
    assert!(
        classes.contains("2 fields  0 virtual methods\n  +0x8  Title  TLabel\n  +0x10  Ok  TButton\n"),
        "{classes}"
    );
    assert_eq!(body("pascal/forms.x86_64.elf", "TMainForm.Click")?, "return arg_0->Title->Caption; }");
    Ok(())
}

#[test]
fn an_instance_of_a_generic_class_is_a_class() -> Result<(), Box<dyn Error>> {
    let classes = run("pascal/generics.x86_64.elf", &["classes"])?;
    assert!(classes.contains("  TList<System.LongInt>  size 0x10  parent TBase  unit Lists.Main  "), "{classes}");
    assert!(classes.contains("  TItems  size 0x10  parent TList<System.LongInt>  "), "{classes}");
    assert!(classes.ends_with("3 classes\n"), "{classes}");
    Ok(())
}

#[test]
fn an_object_a_constructor_made_is_of_the_class_it_was_given() -> Result<(), Box<dyn Error>> {
    let measure = body("pascal/created.x86_64.elf", "MEASURE")?;
    assert!(measure.contains("TOBJECT.CREATE(TCircle, 1)"), "{measure}");
    // TRing inherits from TCircle and overrides Area: the object is no TRing.
    assert!(measure.contains("/* virtual slot 13 (+0xc8) of TCircle: TCIRCLE.AREA */"), "{measure}");
    // The constructors of the runtime library have no names here: their code tells them.
    let shapes = run("pascal/shapes.x86_64.elf", &["c", "0x4011a0"])?;
    assert!(shapes.contains("->Radius = ") && shapes.contains("->Limit = 3;"), "{shapes}");
    Ok(())
}

#[test]
fn an_access_wider_than_a_field_keeps_its_cast() -> Result<(), Box<dyn Error>> {
    let shift = body("pascal/wide.x86_64.elf", "TBook.Shift")?;
    assert!(shift.contains("*(u64 *)(&ptr_1->Side) = 0;"), "{shift}");
    assert!(shift.contains("*(u128 *)(&ptr_1->Price) = *(u128 *)(&ptr_1->Stop);"), "{shift}");
    Ok(())
}

#[test]
fn a_method_of_a_known_class_gets_as_many_arguments_as_it_reads() -> Result<(), Box<dyn Error>> {
    let note = "); /* virtual slot 13 (+0xc8) of TCircle: TCIRCLE.AREA */";
    let twice = body("pascal/created.x86_64.elf", "TWICE")?;
    assert!(twice.contains(&format!(" + 200)(ptr_1{note}")), "{twice}");
    let counted = body("pascal/created.x86_64.elf", "COUNTED")?;
    assert!(counted.contains(&format!(" + 200)(ptr_4{note}")), "{counted}");
    Ok(())
}

/// `Fits` calls `Within(Limit)` and never touches the register that has `Limit` (#531).
#[test]
fn a_parameter_that_goes_on_to_a_virtual_method_is_one() -> Result<(), Box<dyn Error>> {
    let created = "pascal/created.x86_64.elf";
    let fits = run(created, &["c", &address(created, "FITS")?])?;
    assert!(fits.contains("TSHAPE.FITS(const void *arg_0, unk64 arg_1) {"), "{fits}");
    assert!(fits.contains(" + 208)(arg_0, arg_1) != 0; /* virtual slot 14 (+0xd0): TSHAPE.WITHIN */"), "{fits}");
    let called = body(created, "TRY")?;
    assert!(called.contains("return TSHAPE.FITS(v_1, 25);"), "{called}");
    // `nothing()` in front of the call leaves the register alone (#559).
    let after = run(created, &["c", &address(created, "AFTER")?])?;
    assert!(after.contains("TSHAPE.AFTER(unk64 arg_0, unk64 arg_1) {"), "{after}");
    assert!(after.contains("nothing();\n  return TSHAPE.FITS(arg_0, arg_1);"), "{after}");
    Ok(())
}

#[test]
fn a_record_of_function_pointers_is_no_class() -> Result<(), Box<dyn Error>> {
    let created = "pascal/created.x86_64.elf";
    let library = body(created, "LIBRARY")?;
    assert!(library.contains(" + 200)() + 1);") && !library.contains("virtual"), "{library}");
    let calls = run(created, &["calls", &address(created, "LIBRARY")?])?;
    assert!(calls.contains("call qword ptr [rax+0xc8]\n"), "{calls}");
    let calls = run(created, &["calls", &address(created, "TWICE")?])?;
    assert!(calls.contains("[rdx+0xc8] -> virtual slot 13 (+0xc8): "), "{calls}");
    Ok(())
}
