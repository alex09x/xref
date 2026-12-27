/*
 * XRef — conditions, signs and arguments that a listing must not change
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

#![allow(clippy::unwrap_used, clippy::expect_used)]

//! tests/fixtures/native/turned.c, slots.c, casts.c, floats.c and joined.s (#532 to #549). Whole functions run
//! against their listings in tests/roundtrip.rs.

use std::{error::Error, path::Path, process::Command};

type Test = Result<(), Box<dyn Error>>;

fn run(binary: &str, args: &[&str]) -> Result<String, Box<dyn Error>> {
    let binary = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/native").join(binary);
    let output = Command::new(env!("CARGO_BIN_EXE_xref")).arg("-b").arg(binary).args(args).output()?;
    assert!(output.status.success(), "{args:?}: {}", String::from_utf8_lossy(&output.stderr));
    Ok(String::from_utf8(output.stdout)?)
}

/// `name` as `c` prints it without the header, one space for each run of blanks.
fn c(binary: &str, name: &str) -> Result<String, Box<dyn Error>> {
    let sym = run(binary, &["sym", name])?;
    let line = sym.lines().find(|line| line.split("  ").nth(1).is_some_and(|found| found.trim() == name));
    let address = line.and_then(|line| line.split(' ').next()).ok_or_else(|| format!("no {name}: {sym}"))?;
    let text = run(binary, &["c", address])?;
    let (_, code) = text.split_once("\n */\n").ok_or("no header")?;
    Ok(code.split_whitespace().collect::<Vec<_>>().join(" "))
}

/// Checks that the listing of `name` has each of `parts`.
fn has(binary: &str, name: &str, parts: &[&str]) -> Test {
    let text = c(binary, name)?;
    for part in parts {
        assert!(text.contains(part), "{name} of {binary} has no `{part}`: {text}");
    }
    Ok(())
}

/// The way through `note(10)` runs when the gap is not above 5000.
#[test]
fn a_condition_that_turns_around_keeps_what_stands_in_its_brackets() -> Test {
    has("turned.x86_64.elf", "check", &["(-v_1) < 0 ? v_1 : (-v_1)) <= (i64)0x1388) {", "note(10);"])?;
    has("turned.aarch64.elf", "check", &[" >= 0 ? (arg_0 - arg_1) : -(arg_0 - arg_1)) <= 0x1388) { note(0xa);"])
}

/// With a NaN `ja` does not jump, and `a <= b` does not hold.
#[test]
fn a_comparison_of_doubles_turns_around_with_a_not() -> Test {
    has("turned.x86_64.elf", "far", &["if (!(arg_f0 > arg_f1)) { "])?;
    has("turned.aarch64.elf", "far", &["if (!(arg_1 > arg_2)) { "])
}

#[test]
fn a_difference_that_is_1_is_no_comparison_inside_of_it() -> Test {
    has("turned.x86_64.elf", "pick", &["if ((((i64)arg_0 < 6 ? arg_3 : arg_2) - arg_1) == 1) {"])
}

/// `push rax` in front of the call aligns the stack, and `cmovge rsi, rdx` can leave `rsi` as it was.
#[test]
fn a_call_has_the_arguments_that_the_code_sets_for_it() -> Test {
    has("turned.x86_64.elf", "pick", &["note(3); }"])?;
    has("turned.x86_64.elf", "low", &["(i64 arg_0, unk64 arg_1, unk64 arg_2) {", ">= 6 ? arg_2 : arg_1) + 1;"])
}

#[test]
fn a_stack_slot_is_read_with_the_sign_of_the_instruction() -> Test {
    has("slots.x86_64.elf", "place", &["return (arg_0 + (i32)slot_mc);"])?;
    has("slots.x86_64.elf", "scale", &["tens((u32)(i16)slot_16)"])?;
    has("slots.x86_64.elf", "wide", &["return ((i64)(i32)slot_m4 * (i32)slot_m8);"])?;
    has("slots.aarch64.elf", "place", &["return slot_8 + (i32)slot_c;"])?;
    has("slots.aarch64.elf", "wide", &["return (i64)(i32)slot_4 * (i32)slot_8;"])
}

#[test]
fn a_value_keeps_the_width_and_the_sign_of_its_instructions() -> Test {
    for (name, x86, arm) in [
        ("word", "((u16)(arg_0 * 5) + 127)", "& 0xffff) + 0x7f;"),
        ("pick", "(arg_0 != arg_1 ? (u8)arg_1 : 255)", "arg_0 == arg_1 ? 0xff : (arg_1 & 0xff);"),
        ("twice", "((((u32)arg_0 >> 13) & 7) + arg_0)", "((arg_0 >> 13) & 0x7) + arg_0;"),
        ("top", "((i64)(0x7f00000000000000 * arg_0) >> 56)", "return (i64)("),
        ("sum", "((i64)arg_1 + arg_0)", "return (i64)(i32)arg_1 + (i32)arg_0;"),
        ("third", "return (arg_0 / 3);", "return arg_0 / 3;"),
        ("fifth", "return (arg_0 / 5);", "return (i32)arg_0 / 5;"),
        ("full", "(arg_1 != 0xffff ? arg_0 : 3)", "(0xffff & ~arg_1) == 0 ? 3 : arg_0;"),
        // An index of an array stays short.
        ("item", "*(u32 *)(arg_0 + arg_1 * 4);", "*(u32 *)(arg_0 + ((i64)(i32)arg_1 << 2));"),
    ] {
        has("casts.x86_64.elf", name, &[x86])?;
        has("casts.aarch64.elf", name, &[arm])?;
    }
    has("casts.x86_64.elf", "twice", &["unk64 twice(unk64 arg_0) {"])
}

#[test]
fn an_arm64_condition_of_two_comparisons_has_its_brackets() -> Test {
    has("joined.aarch64.elf", "either", &["} while (arg_0 != 0 && (arg_1 == arg_0 || arg_2 == 2));"])
}

#[test]
fn an_arm64_index_is_extended_and_then_shifted() -> Test {
    let load = "*(u32 *)(arg_0 + ((i64)(i32)arg_1 << 2))";
    has("joined.aarch64.elf", "index", &[&format!("((i16){load} << 1)"), "((u8)arg_2 << 2);"])
}

/// The new `v_1` comes from the old `v_2`.
#[test]
fn an_arm64_value_reads_a_register_before_it_changes() -> Test {
    has("joined.aarch64.elf", "order", &["v_1 = (v_2 - 1) + (v_1 + (v_1 << 1)); v_2 = v_2 - 1; if (v_2 == 0) {"])
}

#[test]
fn arm64_bit_instructions_and_pair_loads_have_values() -> Test {
    has("joined.aarch64.elf", "pair", &["u64 pair(const void *arg_0) {", "*(u64 *)arg_0 + *(u64 *)(arg_0 + 0x8);"])?;
    let turned = c("joined.aarch64.elf", "turned")?;
    for part in ["((arg_0 >> 7) | (arg_1 << 57))", "(arg_0 << 27)", "& ~arg_1) != 0)", "((arg_1 & 0xff) << 8)"] {
        assert!(turned.contains(part), "no `{part}`: {turned}");
    }
    assert!(!turned.contains("/*") && !turned.contains("__"), "{turned}");
    Ok(())
}

#[test]
fn an_arm64_function_returns_a_number_in_floating_point() -> Test {
    for (name, parts) in [
        ("scale", ["f64 scale(u32 arg_0, f64 arg_1) {", "return v_1 * tens((i16)arg_0);"]),
        ("half", ["f64 half(u32 arg_0) {", "return (f64)(i32)arg_0 / 2.0;"]),
        ("single", ["f32 single(f32 arg_0, f32 arg_1) {", "return (arg_0 * arg_1) + 1.0;"]),
        ("most", ["f64 most(f64 arg_0, f64 arg_1) {", "return arg_0 > arg_1 ? arg_0 : arg_1;"]),
        ("put", ["void put(const void *arg_0, f64 arg_1) {", "= arg_1 + arg_1; return; }"]),
        ("whole", ["u32 whole(f64 arg_0) {", "return (i32)(arg_0 + 0.5);"]),
        // A jump to another function hands on what it takes and gives back.
        ("pass", ["f64 pass(f64 arg_0) {", "return twice(arg_0);"]),
        // The function saves `d8` on one way only.
        ("early", ["if (arg_0 != 0) { v_1 = arg_1; arg_1 = v_1 + half(arg_0); }", "return arg_1;"]),
    ] {
        has("floats.aarch64.elf", name, &parts)?;
    }
    Ok(())
}
