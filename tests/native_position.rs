/*
 * XRef — 32-bit code that asks for its own address, passes arguments early or in registers, and jumps through
 * tables, in the listing (#587 to #595, #613)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! tests/fixtures/native/position.c with and without -fpic and as a shared library; locals.s, shapes that GCC gives
//! 32-bit code; pushes.s, arguments that wait on the stack; jumps.s, tables that GCC reaches in another way; switches.s, x86-64 code.

use std::{error::Error, path::Path, process::Command};

type Test = Result<(), Box<dyn Error>>;

const PLAIN: &str = "position.i386.elf";
const POSITION: &str = "position.pic.i386.elf";
const SHARED: &str = "position.i386.so";
const LOCALS: &str = "locals.i386.elf";
const PUSHES: &str = "pushes.i386.elf";
const SWITCHES: &str = "switches.x86_64.elf";
const JUMPS: &str = "jumps.i386.elf";

fn run(binary: &str, args: &[&str]) -> Result<String, Box<dyn Error>> {
    let binary = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/native").join(binary);
    let output = Command::new(env!("CARGO_BIN_EXE_xref")).arg("-b").arg(binary).args(args).output()?;
    assert!(output.status.success(), "{args:?}: {}", String::from_utf8_lossy(&output.stderr));
    Ok(String::from_utf8(output.stdout)?)
}

/// The listing of `name` without its header, with one space for each run of blanks.
fn code(binary: &str, name: &str) -> Result<String, Box<dyn Error>> {
    let symbols = run(binary, &["sym", name])?;
    let line = symbols.lines().find(|line| line.split("  ").nth(1).is_some_and(|found| found.trim() == name));
    let address = line.and_then(|line| line.split(' ').next()).ok_or_else(|| format!("no {name}: {symbols}"))?;
    let text = run(binary, &["c", address])?;
    let (_, code) = text.split_once("\n */\n").ok_or("no header")?;
    Ok(code.split_whitespace().collect::<Vec<_>>().join(" "))
}

/// Checks that the listing of `name` has each of `parts`.
fn has(binary: &str, name: &str, parts: &[&str]) -> Test {
    let code = code(binary, name)?;
    for part in parts {
        assert!(code.contains(part), "{name} of {binary} has no `{part}`: {code}");
    }
    Ok(())
}

#[test]
fn code_that_asks_for_its_address_reads_like_code_that_knows_it() -> Test {
    // The tables stand somewhere else.
    let same = |name: &str| -> Test {
        let place = |text: String| text.replace("0x400110", "table").replace("0x400150", "table");
        let (plain, position) = (place(code(PLAIN, name)?), place(code(POSITION, name)?));
        assert_eq!(plain, position, "{name}");
        Ok(())
    };
    ["scale", "look", "count", "far"].into_iter().try_for_each(same)?;
    has(POSITION, "scale", &["f80 scale(f64 arg_0, unk32 arg_2)", "* 1.5f)"])?;
    has(POSITION, "look", &["return *(u32 *)((arg_1 & 3) * 4 + 0x400150);"])
}

#[test]
fn a_table_whose_index_is_multiplied_in_front_of_its_check_has_arms() -> Test {
    has(JUMPS, "times", &["switch (v_2 / 4)", "case 1 (0x1): v_3 = (v_3 * 7);", "case 2 (0x2): v_3 = (v_3 ^ 5);"])
}

#[test]
fn an_entry_can_go_to_the_address_of_the_global_offset_table_itself() -> Test {
    has(JUMPS, "added", &["switch (v_2)", "case 0 (0x0): v_3 = 11;", "case 2 (0x2): v_3 = 33;"])
}

#[test]
fn a_table_that_two_ways_with_a_mask_lead_to_has_arms() -> Test {
    // The register with the address of the global offset table also stays over the call.
    let parts = ["v_2 = (half(v_1) & 3);", "& 3); } switch (v_2)", "case 3 (0x3): return 44;"];
    has(JUMPS, "masked", &parts)?;
    // A function that calls itself has no answer for itself.
    has(JUMPS, "again", &["(again((v_1 - 1)) + 3)"])
}

#[test]
fn an_address_that_stays_on_the_stack_over_calls_is_known_behind_them() -> Test {
    has(POSITION, "busy", &["= far(arg_3, arg_0);", "(own * *(u32 *)((v_4 & 3) * 4 + 0x400150))", "+ hidden)"])?;
    has(SHARED, "busy", &["(*(u32 *)(own) * *(u32 *)(", "+ hidden)"])
}

#[test]
fn a_shared_library_names_its_imports_strings_and_variables() -> Test {
    has(SHARED, "say", &["printf(\"value: %d\", arg_0);", "return puts(\"done\");"])?;
    has(SHARED, "use", &["*(u32 *)(shared) = (*(u32 *)(shared) + v_1);", "void *ptr_2 = own;"])?;
    has(SHARED, "pick", &["v_1 = puts;"])
}

#[test]
fn the_entries_of_a_jump_table_count_from_the_global_offset_table() -> Test {
    let arms = ["if (v_1 > 5)", "switch (v_1) {", "case 2 (0x2): return hidden;", "case 4 (0x4): return 36;"];
    has(POSITION, "choose", &arms)?;
    has(SHARED, "choose", &arms)?;
    has(LOCALS, "apart", &["switch (v_1) {", "case 1 (0x1): return 11;", "case 2 (0x2): return 22;"])
}

#[test]
fn code_without_optimization_jumps_through_tables_too() -> Test {
    has(LOCALS, "slow", &["switch (v_1) {", "case 0 (0x0): return 10;", "case 2 (0x2): return 12;"])?;
    has(SWITCHES, "near", &["switch (v_1 / 4) {", "case 0 (0x0): return 30;", "case 2 (0x2): return 50;"])?;
    has(SWITCHES, "wide", &["switch (arg_0) {", "case 1 (0x1): return 8;"])?;
    has(SWITCHES, "second", &[" / 2) {", "case 1 (0x1): return 90;", "case 2 (0x2): return 100;"])
}

#[test]
fn a_table_of_numbers_is_no_jump_table() -> Test {
    has(SWITCHES, "sign", &["{ return *(i32 *)(", " + (arg_0 & 3) * 4);"])?;
    has(SWITCHES, "short", &["usize v_1 = (arg_0 & 3);", "*(i16 *)(v_1 * 2 + "])
}

#[test]
fn an_argument_goes_to_the_call_that_finds_it_on_the_stack() -> Test {
    has(PUSHES, "nested", &["return two(next(), arg_0);"])?;
    has(PUSHES, "inner", &["return two(std2(arg_0, 5), 11);"])?;
    has(PUSHES, "late", &["= two(arg_0, 1);", "return three(v_1, 2, v_1);"])?;
    // Pushed in front of a branch, and in both blocks that lead to the call.
    has(PUSHES, "choice", &["slot_m4 = arg_0;", "return two(v_1, slot_m4);"])?;
    has(PUSHES, "shared", &["slot_m4 = 3; slot_m8 = v_1; return two(slot_m8, slot_m4);", "slot_m8 = 9;"])
}

#[test]
fn a_pushed_load_comes_before_the_calls_and_stores_behind_it() -> Test {
    has(PUSHES, "early", &["slot_m4 = *(u32 *)(0x40235c); return two(next(), slot_m4);"])?;
    has(PUSHES, "between", &["slot_m4 = *(u32 *)(0x40235c); *(u32 *)(0x40235c) = 77; return two(4, slot_m4);"])
}

#[test]
fn a_push_that_aligns_the_stack_is_no_argument() -> Test {
    has(PUSHES, "aligned", &["aligned(unk32 arg_0) { return two(6, arg_0); }"])?;
    has(LOCALS, "outer", &["unk32 outer(unk32 arg_0, unk32 arg_1)", "= inner(v_1, arg_0);", "return twice(v_2);"])
}

#[test]
fn a_function_of_one_file_takes_arguments_in_eax_and_edx() -> Test {
    has(LOCALS, "inner", &["u32 inner(u32 arg_1, usize arg_2) { return (arg_2 * 3 - arg_1); }"])
}

#[test]
fn a_frame_can_belong_to_one_way_through_a_function() -> Test {
    has(LOCALS, "late", &["late(unk32 arg_0, unk32 arg_1)", "return ((arg_0 + arg_1) * "])
}

#[test]
fn some_instructions_need_nothing_that_the_register_had() -> Test {
    has(LOCALS, "anew", &["u32 anew(unk32 arg_0)", "< arg_0 ? 0xffffffff : 0) & 6);", "(0xffffffff + v_1)"])?;
    has(SWITCHES, "cut", &["return (238 + arg_0);"])
}

#[test]
fn a_condition_that_two_blocks_decide_has_a_name() -> Test {
    let parts = ["= v_1 < 10; return (cc_b_", "< v_1; return (cc_b_", "u8 cc_b_"];
    has(LOCALS, "joined", &parts)
}

#[test]
fn a_call_runs_before_the_load_in_the_same_expression() -> Test {
    has(SWITCHES, "order", &["u32 ret_", " = change(arg_0);", " ^ ret_"])
}

#[test]
fn a_part_of_a_number_on_the_stack_is_read_and_written_as_a_part() -> Test {
    has(SWITCHES, "upper", &["= *(u16 *)((u8 *)&slot_m4 + 2);", "*(u8 *)&slot_m4 = 7;", "+ slot_m4)"])
}

#[test]
fn only_the_lowest_number_has_no_opposite() -> Test {
    has(SWITCHES, "lowest", &["!= 0x80000000) { return 1; }"])
}
