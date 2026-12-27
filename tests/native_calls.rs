/*
 * xref — what a call passes and returns in pseudo-C
 * Copyright (c) 2026 Alexander Panasenko
 *
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

#![allow(clippy::unwrap_used, clippy::expect_used)]

//! tests/fixtures/native/ops.c, args.c, listings.c, loops.c and frames.s (#482, #484, #486, #488, #489,
//! #493 to #498, #500).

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
const OPS: &str = "native/ops.x86_64.so";
const ARGS: &str = "native/args.x86_64.elf";

#[test]
fn an_argument_that_stays_in_its_register_is_passed_on() -> Test {
    has(
        OPS,
        "read_pair",
        &[
            "unk64 read_pair(const void *arg_0, unk64 arg_1, unk64 arg_2) {",
            "unk64 v_1 = *(u64 *)(*(u64 *)(arg_0) + 8)(arg_0, arg_1, 8);",
            "return (*(u64 *)(*(u64 *)(arg_0) + 8)(arg_0, arg_2, 8) + v_1);",
        ],
    )?;
    has(OPS, "rewind", &["*(u64 *)(*(u64 *)(arg_0) + 16)(arg_0, 0);"])?;
    // Nothing is set for the call: the object that the table was read from is still there.
    has(OPS, "finish", &["*(u64 *)(*(u64 *)(arg_0))(arg_0);"])?;
    has(OPS, "load_header", &["load_header(unk64 arg_0, unk64 arg_1) {", "= load(arg_0, arg_1, 16);"])
}

#[test]
fn arm64_calls_pass_on_what_stays_in_its_register() -> Test {
    let arm = "native/ops.aarch64.so";
    has(arm, "read_pair", &["(arg_0, arg_1, 8);", "(arg_0, arg_2, 8) + v_1;"])?;
    has(arm, "finish", &["(*(u64 *)(*(u64 *)arg_0))(arg_0)"])?;
    has(arm, "load_header", &["load_header(u64 arg_0, u64 arg_1) {", "load(arg_0, arg_1, 0x10)"])
}

#[test]
fn a_call_through_a_pointer_takes_and_returns_doubles() -> Test {
    has(OPS, "set", &["(ptr_1, (arg_f0 * arg_f1), ((1.0 - arg_f1) * arg_f0));"])?;
    let meter = c(OPS, "meter")?;
    let (_, call) = meter.split_once("f64 fp_").ok_or_else(|| format!("no result: {meter}"))?;
    let (name, call) = call.split_once(" = ").ok_or_else(|| format!("no result: {meter}"))?;
    assert!(call.starts_with("*(u64 *)(*(u64 *)(ptr_1) + 8)(ptr_1, 2);"), "{meter}");
    assert!(call.contains(&format!("*(f64 *)(arg_0 + 8) = fp_{name};")) && !meter.contains("zmm"), "{meter}");
    let peak = c(OPS, "peak_in")?;
    assert!(peak.starts_with("f64 peak_in(") && peak.contains("return (convert(3, fp_"), "{peak}");
    assert!(!peak.contains("zmm"), "{peak}");
    Ok(())
}

#[test]
fn a_double_that_the_callers_read_is_the_result() -> Test {
    // The loop leaves its counter in rax, and `put` leaves rax as it was.
    let weigh = c(LISTINGS, "weigh")?;
    assert!(weigh.starts_with("f64 weigh(const void *arg_0) {") && weigh.contains("return zmm0;"), "{weigh}");
    let put = c(LISTINGS, "put")?;
    assert!(put.starts_with("void put(void *arg_0, unk64 arg_1) {") && !put.contains("return fp_"), "{put}");
    assert!(put.contains(" = weigh(arg_1); *(f64 *)(arg_0) = fp_"), "{put}");
    Ok(())
}

#[test]
fn a_caller_that_sets_al_after_the_call_reads_its_own_byte() -> Test {
    let hit = c(LISTINGS, "hit")?;
    assert!(hit.starts_with("void hit(unk64 arg_0) {") && !hit.contains("return rax"), "{hit}");
    has(
        LISTINGS,
        "over",
        &["u8 over(i64 arg_0, u32 arg_1) {", "; hit(arg_0); return (((i64)arg_0 > (i64)*(u64 *)", ") & v_1); }"],
    )
}

#[test]
fn values_stored_at_rsp_are_arguments_of_the_call() -> Test {
    has(ARGS, "send", &["return (load(arg_0, arg_1, arg_2) + 1);"])?;
    has("native/args.framed.x86_64.elf", "send", &["return (load(arg_0, arg_1, arg_2) + 1);"])?;
    has("native/args.x86_64.dll", "window", &["slot_28 = 7; slot_20 = 2;", "return (area(3, 4, v_2, v_1, 2, 7) + 1);"])
}

#[test]
fn a_part_of_a_stack_argument_is_named_after_it() -> Test {
    for binary in [ARGS, "native/args.framed.x86_64.elf"] {
        let price = c(binary, "price")?;
        assert!(price.starts_with("unk64 price(unk64 arg_6, unk64 arg_8) {"), "{price}");
        for part in ["(u8)(arg_8 >> 24) == 0", "(u16)arg_8 != 3", "(i32)(arg_8 >> 32)"] {
            assert!(price.contains(part), "no {part}: {price}");
        }
        assert!(!price.contains("rbp") && !price.contains("slot_"), "{price}");
        has(binary, "print", &["print(unk64 arg_6) {", "keep(&arg_6);"])?;
    }
    Ok(())
}

#[test]
fn a_function_without_a_frame_has_its_stack_arguments() -> Test {
    has(ARGS, "load", &["load(unk64 arg_6, unk64 arg_7, unk64 arg_8) { return ((arg_8 * arg_7) + arg_6); }"])?;
    let i386 = "native/args.i386.elf";
    has(i386, "add", &["u32 add(unk32 arg_0, unk32 arg_1) { return (arg_1 + arg_0); }"])?;
    // After pushes: esp has moved between the reads.
    has(ARGS, "pass", &["unk64 arg_7) {", "total(arg_0, arg_1, arg_2, arg_3, arg_4, arg_5, arg_7, arg_6);"])
}

#[test]
fn a_jump_passes_on_a_stack_argument_that_one_way_leaves_alone() -> Test {
    has(LISTINGS, "reset_if", &["unk64 arg_6) {", "return seventh(arg_6); }"])?;
    has(LISTINGS, "first_byte", &["(u32 arg_6) {", "*(u8 *)&arg_6 = 1; return number(arg_6); }"])?;
    for name in ["reset", "reset_letter"] {
        let reset = c(LISTINGS, name)?;
        assert!(!reset.contains("arg_"), "{reset}");
    }
    Ok(())
}

#[test]
fn a_value_stays_in_a_register_that_the_callee_keeps() -> Test {
    has(LISTINGS, "first", &["first(unk64 arg_0, unk64 arg_1) {", "touch(arg_0); return arg_1; }"])?;
    // `lock` keeps rdi and rsi, and `guarded` has them set for what comes behind the call.
    has(LISTINGS, "guarded", &["lock(arg_2); return "])?;
    has(LISTINGS, "product", &["touch(arg_1); return (*(u64 *)(arg_1 + 8) * *(u64 *)(arg_0 + 8)); }"])?;
    has(LISTINGS, "pick", &["touch(ptr_1); } return *(u64 *)(ptr_1 + 8); }"])
}

#[test]
fn saved_registers_are_no_arguments_and_no_statements() -> Test {
    has(LISTINGS, "take", &["add(arg_0); *(u64 *)(ptr_2 + 16) = 0;"])?;
    has(LISTINGS, "walk", &["{ add(arg_0); ", "walk(v_1); }", "return add(*(u64 *)(arg_0 + 8)); }"])?;
    has(LISTINGS, "clear", &["clear(unk64 arg_0, unk64 arg_1, void *arg_2) { add(arg_0); ", " add(arg_1); "])?;
    // `note` saves rax, rcx and rdx, `both` keeps registers in a frame that lea opens.
    has(LISTINGS, "note", &["void note(unk64 arg_0) { keep_last(arg_0); return;"])?;
    has(LISTINGS, "both", &["{ unk64 v_1 = succ(arg_0); unk64 v_2 = (succ(arg_1) + v_1); return v_2; }"])?;
    let card = run(LISTINGS, &["card", &address(LISTINGS, "note")?])?;
    assert!(card.contains(": keep_last\n") && !card.contains("stack0"), "{card}");
    let sites = run(LISTINGS, &["args", &address(LISTINGS, "keep_last")?])?;
    assert!(!sites.contains("stack0"), "{sites}");
    Ok(())
}

#[test]
fn movq_loads_and_stores_the_doubles_of_calls() -> Test {
    let doubles = "native/doubles.x86_64.elf";
    let total = c(doubles, "total")?;
    let (_, loaded) = total.split_once("; f64 ").ok_or_else(|| format!("no second double: {total}"))?;
    let (name, rest) = loaded.split_once(" = *(f64 *)(arg_0 + 8);").ok_or_else(|| format!("no load: {total}"))?;
    assert!(rest.contains(&format!(", {name});")) && !total.contains("zmm"), "{total}");
    has(doubles, "put", &["void put(void *arg_0, f64 arg_f0, f64 arg_f1) {", "*(f64 *)(arg_0 + 8) = arg_f1;"])?;
    // Nothing says that these 8 bytes are a double.
    has(doubles, "keep", &["{ *(u64 *)(arg_0 + 8) = *(u64 *)(arg_1 + 8); return; }"])
}

#[test]
fn a_call_does_not_get_the_address_of_its_table() -> Test {
    let table = "native/table.x86_64.elf";
    has(table, "prepare", &[" + 8)(v_1);", " + 16)(v_2) + 1);"])
}
