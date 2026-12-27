/*
 * xref — values, conditions and names in pseudo-C that must not say something false
 * Copyright (c) 2026 Alexander Panasenko
 *
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

#![allow(clippy::unwrap_used, clippy::expect_used)]

//! tests/fixtures/native/listings.c, loops.c, frames.s, kept.s, signs.c, thunks.c, widths.c and pascal/instances.* (#479 to #481, #483,
//! #485, #487, #490 to #492, #499, #501, #520, #521, #523, #524, #527, #530).

use std::{error::Error, path::Path, process::Command};

type Test = Result<(), Box<dyn Error>>;

fn run(binary: &str, args: &[&str]) -> Result<String, Box<dyn Error>> {
    let binary = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(binary);
    let output = Command::new(env!("CARGO_BIN_EXE_xref")).arg("-b").arg(binary).args(args).output()?;
    assert!(output.status.success(), "{args:?}: {}", String::from_utf8_lossy(&output.stderr));
    Ok(String::from_utf8(output.stdout)?)
}

/// The address `sym` gives for the function `name`.
fn address(binary: &str, name: &str) -> Result<String, Box<dyn Error>> {
    let sym = run(binary, &["sym", name])?;
    let line = sym.lines().find(|line| line.split("  ").nth(1).is_some_and(|found| found.trim() == name));
    Ok(line.and_then(|line| line.split(' ').next()).ok_or_else(|| format!("no {name}: {sym}"))?.to_owned())
}

/// `name` as `c` prints it without the header, one space for each run of blanks.
fn c(binary: &str, name: &str) -> Result<String, Box<dyn Error>> {
    let text = run(binary, &["c", &address(binary, name)?])?;
    let (_, code) = text.split_once("\n */\n").ok_or("no header")?;
    Ok(code.split_whitespace().collect::<Vec<_>>().join(" "))
}

/// Checks that the listing of `name` has each of `lines`.
fn has(binary: &str, name: &str, lines: &[&str]) -> Test {
    let text = c(binary, name)?;
    for line in lines {
        assert!(text.contains(line), "{name} has no `{line}`: {text}");
    }
    Ok(())
}

const LISTINGS: &str = "native/listings.x86_64.elf";

#[test]
fn a_comparison_keeps_the_value_from_before_the_change() -> Test {
    let digits = c(LISTINGS, "digits")?;
    let (_, kept) = digits.split_once("u64 lhs_").ok_or_else(|| format!("no old value: {digits}"))?;
    let (name, rest) = kept.split_once(" = v_1; v_1 = (v_1 / 10);").ok_or("no division")?;
    assert!(rest.contains(&format!("if (lhs_{name} <= 9) {{")), "{digits}");
    has(LISTINGS, "shut", &[" = *(u32 *)(arg_0); *(u32 *)(arg_0) = 0; if (lhs_"])
}

/// C computes a sum of bytes as an `int`: without the casts both conditions say something else.
#[test]
fn a_test_of_a_range_keeps_the_width_of_the_sum() -> Test {
    has(LISTINGS, "graphs", &["while ((u8)(((u8 *)arg_0)[v_1] + 224) <= 94) {"])?;
    has(LISTINGS, "digit_test", &["if ((u32)(*(i8 *)(arg_0) - 48) > 9) {"])
}

/// The variables of a comparison have new values where its branch prints.
#[test]
fn an_arm64_condition_keeps_the_values_that_it_compared() -> Test {
    let kept = "native/kept.aarch64.elf";
    for (name, line) in [
        ("countdown", "arg_1 = arg_1 - 1; if (arg_1 == 0) {"),
        ("steps", "arg_1 = arg_1 - 1; if (arg_1 == 0) {"),
        ("both", "v_1 = arg_1; arg_1 = arg_1 - 1; if (arg_0 != 0) {"),
        ("pick", "v_1 = arg_0 < 5 ? arg_1 : 7; arg_0 = arg_1 + 1;"),
    ] {
        has(kept, name, &[line])?;
    }
    // The result of the difference is gone before the branch, a signed value stays signed, and a slot of
    // the stack changes like memory.
    has(kept, "replaced", &["; arg_1 = 5; if (lhs_", " == 1) { return arg_1; }"])?;
    has(kept, "below", &["; *(u32 *)arg_0 = 0; return (i32)lhs_", " < 0 ?"])?;
    has(kept, "slots", &[" = slot_4; slot_4 = arg_1; return lhs_"])?;
    has(kept, "moved", &["v_1 = *(u32 *)arg_0; *(u32 *)arg_0 = arg_1; *(u32 *)(arg_0 + 0x4) = v_1;"])?;
    let last = c(kept, "last")?;
    let (_, old) = last.split_once("u32 lhs_").ok_or_else(|| format!("no old value: {last}"))?;
    let (name, rest) = old.split_once(" = arg_1; arg_1 = arg_1 - 1;").ok_or_else(|| format!("no order: {last}"))?;
    assert!(rest.contains(&format!("if (lhs_{name} <= 1) {{")), "{last}");
    let swap = c(kept, "swap")?;
    let (_, old) = swap.split_once("u32 lhs_").ok_or_else(|| format!("no old value: {swap}"))?;
    let (name, rest) = old.split_once(" = *(u32 *)arg_0; *(u32 *)arg_0 = arg_1;").ok_or("no order")?;
    assert!(rest.contains(&format!("return lhs_{name} == 5 ?")), "{swap}");
    let chain = c(kept, "chain")?;
    let (guard, rest) = chain.split_once(" = arg_0 == 1; arg_0 = arg_0 + 3; u32 lhs_").ok_or("no guard")?;
    let guard = guard.rsplit(' ').next().unwrap_or_default();
    assert!(
        rest.contains(&format!("if ({guard} != 0 && lhs_")) && rest.contains(" = arg_1; arg_1 = arg_1 + 4;"),
        "{chain}"
    );
    Ok(())
}

/// `edi` is the low half of a variable that the code stores whole.
#[test]
fn a_part_of_a_register_has_a_cast_where_the_rest_can_be_set() -> Test {
    let binary = "native/widths.x86_64.elf";
    has(binary, "low_half", &["low_half(unk64 arg_0) {", "((u32)arg_0 < 5)"])?;
    has(binary, "low_byte", &["return (((u8)v_1 != 7) + 1);"])?;
    has(binary, "halve_low", &["halve_low(u64 arg_0) {", "return ((u32)arg_0 >> 1);"])?;
    has(binary, "divide_low", &["return ((u32)arg_0 / 7);"])?;
    has(binary, "byte", &["if (*(u8 *)(arg_0) == 7) {"])?;
    // Only the low half of the result is read, so that is what the variable has.
    has(binary, "long_text", &["i32 v_1 = measure(arg_0);"])?;
    let binary = "native/widths.aarch64.elf";
    has(binary, "low_half", &["return (u32)arg_0 < 5 ?"])?;
    has(binary, "halve_low", &["return (u32)arg_0 >> 1;"])?;
    has(binary, "byte", &["if (*(u8 *)arg_0 == 7) {"])
}

#[test]
fn an_arm64_condition_has_its_sign() -> Test {
    for (name, line) in [
        // `cmn w8, #0xb` compares with -11.
        ("digit", "if ((u32)(*(i8 *)arg_0 - 0x3a) <= 0xfffffff5) {"),
        ("graphs", "if (v_2 - 0x20 >= 0x5f) {"),
        ("low", "return (i32)*(u32 *)arg_0 < 5 ?"),
        ("few", "return *(u32 *)(arg_0 + 0x4) < 5 ?"),
        ("below", "return (i32)*(u32 *)arg_0 < 0 ?"),
        ("halve", "return (i32)*(u32 *)arg_0 >> 3;"),
        ("divide", "return (i32)*(u32 *)arg_0 / arg_1;"),
        ("share", "return *(u32 *)(arg_0 + 0x4) / arg_1;"),
        ("field", "return (i32)(*(u32 *)(arg_0 + 0x8) << 22) >> 26;"),
        ("either", "return (arg_1 == 2 || arg_0 == 1) && arg_2 > 7 ?"),
        ("heavy", "return *(f32 *)(arg_0 + 0xc) <= arg_1 ? 2 :"),
        ("light", "if (*(f32 *)(arg_0 + 0xc) < arg_1) {"),
    ] {
        has("native/signs.aarch64.elf", name, &[line])?;
    }
    Ok(())
}

#[test]
fn a_flag_that_nothing_reads_leaves_no_line() -> Test {
    for name in ["check", "find", "walk", "text_at"] {
        let text = c(LISTINGS, name)?;
        assert!(!text.contains("cf_") && !text.contains("lhs_"), "{name}: {text}");
    }
    has(LISTINGS, "check", &["(following(arg_1) << 5);", "*(f64 *)(arg_0 + v_1);"])?;
    has(LISTINGS, "find", &["ptr_2 = (ptr_2 + 1); v_1 = (v_1 - 1); } while (v_1 != 0);"])
}

#[test]
fn a_division_in_a_loop_reads_the_value_of_this_pass() -> Test {
    has(LISTINGS, "cut", &["u64 v_1 = arg_0;", "do { v_1 = (v_1 / 10); v_2 = (v_2 - 1); } while ("])
}

#[test]
fn a_stub_belongs_to_the_import_of_its_own_jump() -> Test {
    let thunks = "native/thunks.x86_64.dylib";
    for (caller, import) in [("_first", "apple"), ("_second", "banana"), ("_third", "cherry")] {
        has(thunks, caller, &[format!("return ({import}() + ").as_str()])?;
        let callers = run(thunks, &["callers", import])?;
        assert!(callers.contains(&format!(" {caller}  call ")) && callers.contains("\n1 hits\n"), "{callers}");
    }
    Ok(())
}

#[test]
fn a_sign_extending_load_reads_a_signed_type() -> Test {
    has(LISTINGS, "low", &["return *(i8 *)(arg_0); }"])?;
    has(LISTINGS, "below", &["(*(i8 *)(arg_0));"])?;
    has(LISTINGS, "back", &["[*(i32 *)(arg_1)]; }"])?;
    has(LISTINGS, "wrap", &["return (i8)(arg_1 + arg_0); }"])
}

#[test]
fn a_string_move_is_no_move_of_a_double() -> Test {
    has(LISTINGS, "copy", &["/* rep movsd [rdi], [rsi]; rcx = 14,", "*(u32 *)(arg_0) = 8; return arg_0; }"])?;
    let keep = c(LISTINGS, "keep")?;
    assert!(keep.contains("/* movsd [rdi], [rsi];") && !keep.contains("f64"), "{keep}");
    Ok(())
}

#[test]
fn a_mask_of_either_name_flips_the_sign_of_a_double() -> Test {
    has(LISTINGS, "gap", &["f64 gap(f64 arg_f0, f64 arg_f1) { return fabs((arg_f0 - arg_f1)); }"])?;
    has(LISTINGS, "minus", &["f64 minus(f64 arg_f0) { return (-arg_f0); }"])
}

#[test]
fn the_bits_of_a_double_are_no_conversion() -> Test {
    let exponent = c(LISTINGS, "exponent")?;
    assert!(exponent.contains("((f64_bits((arg_f0 * arg_f1)) >> 52) & 0x7ff)"), "{exponent}");
    assert!(!exponent.contains("zmm"), "{exponent}");
    has(LISTINGS, "scale", &["f64 scale(unk64 arg_0, f64 arg_f0) {", "return (arg_f0 * f64_from_bits(v_1)); }"])
}

#[test]
fn the_address_of_the_lowest_local_leaves_the_function() -> Test {
    has(LISTINGS, "measure", &["slot_0 = arg_0; *(u64 *)", " = &slot_0; change(); return slot_0; }"])?;
    has(LISTINGS, "letters", &["((u8 *)&slot_0)[v_1] = ((v_1 & 7) + 97);", "return text_at(&slot_0, arg_0); }"])
}

#[test]
fn an_exchange_returns_the_old_value() -> Test {
    has(LISTINGS, "release", &["v_2 = __sync_fetch_and_add((u32 *)(arg_0 + 8), -1); return (v_2 - 1); }"])?;
    has(LISTINGS, "replace", &["= __atomic_exchange_n((u64 *)(arg_0), arg_1, __ATOMIC_SEQ_CST); return v_1; }"])
}

#[test]
fn generic_and_nested_pascal_classes_have_names() -> Test {
    let binary = "pascal/instances.x86_64.elf";
    let methods = ["TLIST$1$CRC5A3C21F7.ADD", "TLIST$1$CRC5A3C21F7.TENUMERATOR.MOVENEXT", "TITEMS.TCURSOR.NEXT"];
    let calls = run(binary, &["calls", &address(binary, "report")?])?;
    let report = c(binary, "report")?;
    for method in methods {
        assert!(calls.contains(&format!(" {method}\n")), "{calls}");
        assert!(report.contains(&format!("{method}(arg_")), "{report}");
    }
    has("pascal/instances.dwarf.x86_64.elf", "report", &["TLIST$1$CRC5A3C21F7::Add(arg_0, 7);"])
}

#[test]
fn a_branch_on_a_constant_leaves_the_code_out_that_never_runs() -> Test {
    let trace = c(LISTINGS, "trace")?;
    assert!(
        trace.contains(": the binary tests a constant, 0x") && trace.contains(" never runs */ if (v_1 == 2) {"),
        "{trace}"
    );
    assert!(!trace.contains("log_kind") && !trace.contains("0 != 0"), "{trace}");
    // The reader who asks for an instruction in it gets it.
    let calls = run(LISTINGS, &["calls", &address(LISTINGS, "trace")?])?;
    let site = calls.lines().find(|line| line.ends_with(" log_kind")).and_then(|line| line.split(' ').next());
    let slice = run(LISTINGS, &["slice", &address(LISTINGS, "trace")?, "--to", site.ok_or("no call")?])?;
    assert!(slice.contains("log_kind(arg_0);"), "{slice}");
    Ok(())
}

#[test]
fn a_slice_has_the_whole_object_that_a_call_gets() -> Test {
    let slice = run(LISTINGS, &["slice", &address(LISTINGS, "reuse")?, "--to", "send_msg"])?;
    assert!(slice.contains("      slot_20 = v_3;\n"), "{slice}");
    let code = "native/code.x86_64.elf";
    let resend = run(code, &["slice", &address(code, "resend")?, "--to", "worth"])?;
    assert!(resend.contains("  slot_58 = *(u64 *)(arg_0 + 24);\n"), "{resend}");
    Ok(())
}

#[test]
fn string_instructions_leave_their_registers_behind() -> Test {
    let strings = "native/strings.x86_64.elf";
    has(strings, "length", &["{ return strlen(arg_0); }"])?;
    has(
        strings,
        "append",
        &[
            "/* rep movsb [rdi], [rsi]; rcx = arg_2, rsi = arg_1, rdi = arg_0 */",
            "u8 *ptr_1 = (arg_0 + arg_2); *(u8 *)(ptr_1) = 0;",
        ],
    )
}

/// `rep movsb` moves bytes, and `rdi` and `rsi` hold addresses (#558).
#[test]
fn the_addresses_of_a_string_instruction_are_pointers() -> Test {
    let strings = "native/strings.x86_64.elf";
    for (name, signature) in [
        ("length", "length(const u8 *arg_0) {"),
        ("append", "append(u8 *arg_0, const u8 *arg_1, unk64 arg_2) {"),
        ("same", "same(const u8 *arg_0, const u8 *arg_1, unk64 arg_2) {"),
    ] {
        has(strings, name, &[signature])?;
    }
    Ok(())
}
