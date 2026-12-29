/*
 * XRef — numbers in floating point and vectors in pseudo-C
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! tests/fixtures/native/simd.c (#562 to #571) and masks.s (#573). tests/roundtrip.rs compares what such listings compute.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::{error::Error, path::Path, process::Command};

type Test = Result<(), Box<dyn Error>>;

const X86: &str = "simd.x86_64.elf";
const ARM: &str = "simd.aarch64.elf";

fn run(binary: &str, args: &[&str]) -> Result<String, Box<dyn Error>> {
    let binary = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/native").join(binary);
    let output = Command::new(env!("CARGO_BIN_EXE_xref")).arg("-b").arg(binary).args(args).output()?;
    assert!(output.status.success(), "{args:?}: {}", String::from_utf8_lossy(&output.stderr));
    Ok(String::from_utf8(output.stdout)?)
}

/// Checks that the listing of `name`, with one space for each run of blanks, has each of `parts`.
fn has(binary: &str, name: &str, parts: &[&str]) -> Test {
    let symbols = run(binary, &["sym", name])?;
    let line = symbols.lines().find(|line| line.split("  ").nth(1).is_some_and(|found| found.trim() == name));
    let address = line.and_then(|line| line.split(' ').next()).ok_or_else(|| format!("no {name}: {symbols}"))?;
    let text = run(binary, &["c", address])?;
    let (_, code) = text.split_once("\n */\n").ok_or("no header")?;
    let code = code.split_whitespace().collect::<Vec<_>>().join(" ");
    for part in parts {
        assert!(code.contains(part), "{name} of {binary} has no `{part}`: {code}");
    }
    Ok(())
}

#[test]
fn an_arm64_constant_is_the_number_and_not_its_bits() -> Test {
    has(ARM, "percent", &["return arg_0 / 100.0;"])?;
    has(ARM, "sum", &["f64 sum(const void *arg_0, i64 arg_1) {", "= 0.0;"])?;
    has(ARM, "choose", &["return arg_0 + (arg_0 <= 0.5 ? 3.0 : 0.5);"])
}

#[test]
fn an_arm64_conditional_comparison_joins_two_conditions() -> Test {
    has(ARM, "inside", &["return arg_0 < 1000000.0 && arg_0 > 0.0 ? arg_1 : 3.0;"])?;
    has(ARM, "number", &["return !isnan(arg_0) ? arg_0 : arg_1;"])?;
    has(X86, "number", &["return (!isnan(arg_f0) ? arg_f0 : arg_f1);"])
}

#[test]
fn a_result_and_a_variable_keep_their_upper_bits() -> Test {
    has(X86, "store_one", &["unk64 store_one(void *arg_0, unk64 arg_1) {", "return arg_1;"])?;
    has(X86, "field_or_low", &["i32 v_1 = arg_1;", "if ((i16)(u16)v_1 <= 7) {", "return arg_2 < (u8)v_1;"])
}

#[test]
fn a_double_in_a_table_or_a_stack_slot_is_a_double() -> Test {
    has(X86, "choose", &["(arg_f0 + *(f64 *)("])?;
    has(X86, "keep_over", &["f64 slot_0;", "slot_0 = arg_f1;"])
}

#[test]
fn a_variable_with_numbers_and_an_address_is_no_pointer() -> Test {
    has(ARM, "reuse", &["u64 v_4;", "v_4 = arg_0 + 0xc;", "v_4 = *(u8 *)(ptr_1 + 0x8);"])
}

#[test]
fn masks_of_a_comparison_make_a_choice() -> Test {
    has(X86, "less", &["f64 less(f64 arg_f0, f64 arg_f1) { return (arg_f0 < arg_f1 ? 1.5 : arg_f1); }"])?;
    has(X86, "lessf", &["return (arg_f0 <= arg_f1 ? 1.5f : arg_f1);"])?;
    has(X86, "ordered", &["return ((arg_f1 < arg_f2) && (arg_f0 < arg_f1)); }"])?;
    has(X86, "cut", &["return (f64)(i32)(arg_f0);"])?;
    has(ARM, "less", &["return arg_0 < arg_1 ? 1.5 : arg_1;"])
}

#[test]
fn masks_of_the_sign_are_fabs_and_copysign() -> Test {
    has(X86, "with_sign", &["f64 with_sign(f64 arg_f0, f64 arg_f1) {", "return copysign(fabs(arg_f0), arg_f1);"])?;
    has(X86, "below", &["return (-fabs(arg_f0));"])?;
    // The mask is loaded in front of the loop.
    has(X86, "sizes", &["= (zmm0 + fabs(((f64 *)arg_0)[v_1]));"])?;
    has(ARM, "with_sign", &["f64 with_sign(f64 arg_0, f64 arg_1) { return copysign(arg_0, arg_1); }"])
}

#[test]
fn a_move_of_two_fields_sets_two_slots() -> Test {
    has(X86, "pass", &["slot_0 = *(u64 *)(arg_0);", "slot_8 = *(u64 *)(arg_0 + 8);", "slot_8 = (slot_8 + arg_1);"])?;
    has(ARM, "pass", &["slot_30 = (u64)v_1;", "slot_28 = (u64)(v_1 >> 64);"])
}

#[test]
fn a_parameter_that_waits_on_the_stack_is_in_the_signature() -> Test {
    has(X86, "keep", &["f64 keep(f64 arg_f0, f64 arg_f1) {", "slot_0 = arg_f0;", "(half(arg_f1) * slot_0)"])
}

#[test]
fn a_counter_is_no_result_of_a_function_with_a_number() -> Test {
    has(ARM, "scale", &["f32 scale(i64 arg_0, f32 arg_1, f64 arg_2) {", "return arg_1 + (f32)arg_2;"])?;
    has(X86, "scale", &["f32 scale(", "((arg_f0 * zmm2) + zmm3)"])
}

#[test]
fn a_float_is_computed_as_a_float() -> Test {
    has(ARM, "ratio", &["(f64)((f32)v_1 / (f32)v_2)"])?;
    has(X86, "ratio", &["((f32)(arg_f0) / (f32)(arg_f1))"])
}

/// Free Pascal takes the address of a constant into a register first.
#[test]
fn a_constant_behind_a_register_is_a_number() -> Test {
    const MASKS: &str = "masks.x86_64.elf";
    has(MASKS, "small", &["= fabs(arg_f0);", " >= 0.5"])?;
    has(MASKS, "sizes", &["f64 sizes(", " + fabs(*(f64 *)("])?;
    has(MASKS, "third", &["return (arg_f0 * 1.25);"])?;
    // In a loop the register goes on.
    has(MASKS, "total", &["*(f64 *)(ptr_1)", "ptr_1 = (ptr_1 + 8);"])?;
    let pascal = "../pascal/items.symtab.x86_64.elf";
    has(pascal, "FREXP", &["= fabs(arg_f0); if (fp_404804 < 0.5) {", "if (isnan(fp_404841)) break;", "(arg_f0 * 2.0)"])
}
