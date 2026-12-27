/*
 * XRef — conditions, signs and arguments that a listing must not change
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

#![allow(clippy::unwrap_used, clippy::expect_used)]

//! tests/fixtures/native/turned.c, slots.c, casts.c, calls.c, floats.c and joined.s (#532 to #556). Whole functions run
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
    has("joined.aarch64.elf", "either", &["} while (v_1 != 0 && (arg_1 == v_1 || arg_2 == 2));"])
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

/// `mov x0, #0x100000001` behind the last read of `w0`, and `add w1, w9, w10` between `cmp w1, #10` and `csel`.
#[test]
fn an_arm64_parameter_keeps_its_value_when_its_register_takes_another() -> Test {
    has(
        "joined.aarch64.elf",
        "reused",
        &["u64 reused(u32 arg_0) {", "v_1 = 0x100000001; v_2 = arg_0;", "return v_1;"],
    )?;
    has("joined.aarch64.elf", "changed", &["return (((i32)arg_1 < 0xa ? arg_0 : arg_2) + "])?;
    has("joined.aarch64.elf", "taken", &["return note(2, arg_1, arg_2, note);"])
}

#[test]
fn an_arm64_sum_of_128_bits_has_its_carry() -> Test {
    let sum = "((arg_1 + arg_3) + ((u64)(arg_0 + arg_2) < arg_0))";
    has("joined.aarch64.elf", "added", &[&format!("({sum} - (arg_0 + arg_2 < arg_4))")])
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
        ("single", ["f32 single(f32 arg_0, f32 arg_1) {", "return fmaf(arg_0, arg_1, 1.0);"]),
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

/// `mov eax, eax` behind a call takes the low half of the result, and `movzx eax, ax` a word of it.
#[test]
fn the_result_of_a_call_is_cut_where_the_code_cuts_it() -> Test {
    for (name, x86, arm) in [
        ("half", "((u32)size(arg_0) + arg_0);", "return arg_0 + (u32)size(arg_0);"),
        ("word", "u32 v_2 = low(arg_0, arg_1); return ((u64)(u16)v_2 + v_1);", "(low(arg_0, arg_1) & 0xffff) + arg_0;"),
        // `low` returns no more than 32 bits.
        ("fits", "u32 v_1 = low(arg_0, arg_1); return (v_1 % 1000);", "v_1 = low(arg_0, arg_1); return v_1 % 1000;"),
    ] {
        has("calls.x86_64.elf", name, &[x86])?;
        has("calls.aarch64.elf", name, &[arm])?;
    }
    Ok(())
}

/// A result that two instructions read has a variable, and the parameter in its register keeps its own.
#[test]
fn an_arm64_call_runs_once() -> Test {
    has("calls.aarch64.elf", "again", &["v_1 = size(arg_0); v_2 = v_1; return mix(v_1, v_1) + v_2;"])?;
    has(
        "calls.aarch64.elf",
        "chosen",
        &["v_1 = mix(arg_0, arg_0) & 0xff; return (i32)arg_1 < (i32)v_1 ? v_1 : (v_1 + 1);"],
    )?;
    has("calls.aarch64.elf", "behind", &["return arg_0 + (mix(arg_1, 5) * arg_1);"])
}

/// `cmp edi, 5; jl L; jmp mix`: the comparison reads half of what `mix` gets.
#[test]
fn a_parameter_that_goes_on_to_a_callee_keeps_its_width() -> Test {
    has("calls.x86_64.elf", "hands_on", &["unk64 hands_on(i64 arg_0) {", "return mix(arg_0, 1);"])?;
    has("calls.aarch64.elf", "hands_on", &["u64 hands_on(i64 arg_0) {", "return mix(arg_0, 1);"])
}

/// `cmp al, cl; js`: the difference can overflow, and then `a < b` says the opposite.
#[test]
fn the_sign_of_a_difference_is_no_comparison() -> Test {
    has("calls.x86_64.elf", "below", &["(i32)(arg_0 - arg_1) < 0 ? arg_0 : arg_1"])?;
    has("calls.x86_64.elf", "before", &["return (i8)(arg_0 - arg_1) >= 0;"])?;
    has("calls.aarch64.elf", "below", &["(i32)(arg_0 - arg_1) < 0 ? arg_0 : arg_1"])
}

#[test]
fn an_int_keeps_the_type_that_its_place_needs() -> Test {
    has("calls.aarch64.elf", "far", &["return (u32)((i32)arg_0 / 7) - 2 < 0x31 ? 0x80 : 5;"])?;
    has("calls.aarch64.elf", "longer", &["return arg_0 < 8 ? 0xffffffff : (i64)(i16)arg_1;"])?;
    has("calls.x86_64.elf", "longer", &[">= 8 ? (i64)(i16)arg_1 : 0xffffffff);"])
}

#[test]
fn rotations_and_the_second_byte_of_a_register_have_values() -> Test {
    has("calls.x86_64.elf", "turned", &["return ((u32)((arg_0 << 7) | (arg_0 >> 25)) + arg_1);"])?;
    has("calls.x86_64.elf", "second", &["u8 v_1 = ((u32)arg_0 >> 8); return v_1 * 3;"])?;
    has("calls.x86_64.elf", "spun", &["return ((arg_0 << (arg_1 & 31)) | (arg_0 >> (-arg_1 & 31)));"])?;
    has("calls.aarch64.elf", "spun", &["(arg_0 >> ((0 - arg_1) & 31)) | (arg_0 << (-(0 - arg_1) & 31));"])?;
    has("calls.aarch64.elf", "zeros", &["return __clz(arg_0 | 1);"])?;
    has("calls.aarch64.elf", "swapped", &["return __builtin_bswap64(arg_0) + 1;"])?;
    // The rotation has the result twice, and the call runs once.
    for binary in ["calls.x86_64.elf", "calls.aarch64.elf"] {
        assert_eq!(c(binary, "stirred")?.matches("low(").count(), 1, "{binary}");
    }
    Ok(())
}
