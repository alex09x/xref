/*
 * XRef — the x87 unit, packed masks and values that change places, in the listing (#575 to #585)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! tests/fixtures/native/x87.c, 32-bit code without SSE; status.s, x87 code in the style of older compilers;
//! lanes.c, masks for more than one number; swaps.s, registers and parts of them.

use std::{error::Error, path::Path, process::Command};

type Test = Result<(), Box<dyn Error>>;

const X87: &str = "x87.i386.elf";
const STATUS: &str = "status.i386.elf";
const LANES: &str = "lanes.x86_64.elf";
const SWAPS: &str = "swaps.x86_64.elf";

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
fn a_store_has_the_width_of_the_instruction() -> Test {
    has(
        X87,
        "put",
        &["*(f32 *)(ptr_1) = ", "*(f64 *)(ptr_1 + 4) = ((f80)arg_1 + arg_1);", "*(f80 *)(ptr_1 + 12) = arg_1;"],
    )?;
    has(X87, "put", &["slot_e = (i16)arg_1;", "slot_14 = (i32)arg_1;", "slot_18 = (i64)arg_1;"])
}

#[test]
fn a_mask_for_all_lanes_is_an_operation_with_16_bytes() -> Test {
    let doubles = "= (*(u128 *)(arg_0) & ((u128)0x7fffffffffffffff << 64 | 0x7fffffffffffffff));";
    has(LANES, "vabs", &[doubles])?;
    has(LANES, "vneg", &["= (*(u128 *)(arg_0) ^ ((u128)0x8000000000000000 << 64 | 0x8000000000000000));"])?;
    has(LANES, "fabs4", &["= (*(u128 *)(arg_0) & ((u128)0x7fffffff7fffffff << 64 | 0x7fffffff7fffffff));"])
}

#[test]
fn a_function_returns_a_number_in_st0() -> Test {
    has(X87, "area", &["f80 area(f64 arg_0) { return ((f80)arg_0 * 3.141592653589793); }"])?;
    has(X87, "most", &["f80 most(f80 arg_0, f80 arg_3) { return ((arg_0 > arg_3) ? arg_0 : arg_3); }"])?;
    has(X87, "sum", &["f80 x87_0;", "x87_0 = 0.0;", "return x87_0;"])?;
    // The caller throws nothing away, and gets nothing in `eax`.
    has(X87, "nothing", &["void nothing(unk32 arg_0, f64 arg_1) {", "*(f64 *)(ptr_1) = third(arg_1);"])
}

#[test]
fn numbers_pass_to_a_call_on_the_stack() -> Test {
    has(X87, "both", &["f80 both(f64 arg_0, f32 arg_2, unk32 arg_3) {", "third(arg_0);", "third(arg_2);"])?;
    has(X87, "calls", &["most(arg_1, fp_", ", 1.0) + "])?;
    has(X87, "uses", &["u32 uses(unk32 arg_0, f64 arg_1) {"])?;
    // `push ecx; push ecx` makes the room, and a helper finds its argument on the x87 stack.
    has(STATUS, "pushes", &["return twice(arg_0);"])?;
    has(STATUS, "ftol", &["u32 ftol(f80 x87_0) {", "(i64)x87_0;"])?;
    has(STATUS, "toint", &["return (ftol(((f80)arg_0 * 0.5)) + 3);"])
}

#[test]
fn a_comparison_goes_through_the_status_word() -> Test {
    has(STATUS, "greater", &["if (arg_0 > arg_2) {"])?;
    has(STATUS, "equal", &["if (arg_0 == arg_2) {"])?;
    has(STATUS, "delphi", &["if (arg_0 > 0.5) {"])?;
    has(STATUS, "gccold", &["(arg_2 > arg_0 ? 0 : arg_2 < arg_0 ? 0x100 : arg_2 == arg_0 ? 0x4000 : 0x4500);"])
}

#[test]
fn an_exponent_of_any_size_scales_a_number() -> Test {
    has(STATUS, "scaled", &["return scalbl(arg_0, *(i64 *)&arg_2);"])?;
    has(STATUS, "shifted", &["return ldexpl(arg_0, (i32)"])?;
    has(STATUS, "raised", &["return scalbl(arg_0, truncl(arg_2));"])
}

#[test]
fn the_functions_of_the_unit_have_names_in_c() -> Test {
    has(STATUS, "power", &["(arg_2 * log2l(arg_0));", "expm1l(", " * M_LN2l", "return scalbl(", ", fp_401394);"])?;
    has(STATUS, "angle", &["return tanl(atan2l(sinl(arg_0), cosl(arg_0)));"])?;
    has(STATUS, "rest", &["x87_1 = fmodl(x87_1, x87_0); return x87_1;"])?;
    has(STATUS, "cut", &["slot_4 = (i32)arg_0;"])
}

#[test]
fn registers_change_places() -> Test {
    has(SWAPS, "swapped", &["if (arg_2 != 0) { ptr_1 = arg_1; } return *(u64 *)(ptr_1);"])?;
    // An instruction without pseudo-C says what it has left.
    has(SWAPS, "features", &["/* cpuid; ", " = rcx; /* after cpuid */", " & 0x100000)"])
}

#[test]
fn an_address_reaches_a_loop_and_comes_as_a_number() -> Test {
    has(SWAPS, "in_loop", &["(zmm0 + fabs(*(f64 *)(ptr_2)));"])?;
    has(SWAPS, "by_number", &["return fabs(arg_f0);"])
}

#[test]
fn a_part_of_a_register_leaves_the_rest() -> Test {
    has(SWAPS, "or_high", &["v_1 = (v_1 | 0xc00);"])?;
    has(SWAPS, "put_high", &["v_1 = ((v_1 & ~0xff00) | ((u32)(u8)arg_1 << 8));"])?;
    for name in ["clear_low", "clear_low2"] {
        has(SWAPS, name, &["v_1 = (v_1 & ~0xff); return (v_1 + *(u32 *)(arg_0));"])?;
    }
    // The sign goes up to 16 bits only.
    has(SWAPS, "short_sign", &["u32 v_1 = (u16)(i8)arg_1;", "if (v_1 < (u16)arg_0) {"])?;
    has(SWAPS, "wide_byte", &["return (u16)(i8)arg_1 > 255;"])
}

#[test]
fn a_pointer_whose_copy_is_stored_to_is_not_const() -> Test {
    has(SWAPS, "through_copy", &["through_copy(void *arg_0, u32 arg_1, unk64 arg_2) {", " void *ptr_2 = arg_0;"])
}

#[test]
fn a_zero_is_divided_as_a_number() -> Test {
    has(SWAPS, "no_number", &["return (0.0f / 0.0f);"])
}

#[test]
fn one_comparison_serves_two_jumps_over_filler() -> Test {
    has(SWAPS, "twice_tested", &["if (arg_0 < arg_1) { return 1; }", "if (arg_0 > arg_1) { return 2; } return 3;"])
}

#[test]
fn a_number_lives_over_a_call_and_goes_through_a_general_register() -> Test {
    has(SWAPS, "kept", &["f64 kept(f64 arg_f0, f64 arg_f1) { return (quiet(arg_f1) + arg_f0); }"])?;
    has(SWAPS, "single", &["return f32_bits(arg_f1);"])?;
    has(SWAPS, "through", &["= f64_from_bits(v_1); return quiet(fp_"])
}
