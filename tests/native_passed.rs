/*
 * XRef — calls that pass values of several sizes in the same places of the stack, in the listing (#597 to #604, #606 to #611, #616, #617, #624)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! tests/fixtures/native/passed.c with x87 code and with SSE2; reuse.s, 32-bit code with a second use for a place or a
//! register; pushed.s, x86-64 code that pushes a `long double`.

use std::{error::Error, path::Path, process::Command};

type Test = Result<(), Box<dyn Error>>;

const X87: &str = "passed.i386.elf";
const SSE: &str = "passed.sse2.i386.elf";
const REUSE: &str = "reuse.i386.elf";
const PUSHED: &str = "pushed.x86_64.elf";

fn run(binary: &str, args: &[&str]) -> Result<String, Box<dyn Error>> {
    let binary = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/native").join(binary);
    let output = Command::new(env!("CARGO_BIN_EXE_xref")).arg("-b").arg(binary).args(args).output()?;
    assert!(output.status.success(), "{args:?}: {}", String::from_utf8_lossy(&output.stderr));
    Ok(String::from_utf8(output.stdout)?)
}

/// The listing of `name` without its header, with one space for each run of blanks.
fn code(binary: &str, name: &str) -> Result<String, Box<dyn Error>> {
    code_with(binary, name, &[])
}

/// [`code`] with more options for `c`.
fn code_with(binary: &str, name: &str, options: &[&str]) -> Result<String, Box<dyn Error>> {
    let symbols = run(binary, &["sym", name])?;
    let line = symbols.lines().find(|line| line.split("  ").nth(1).is_some_and(|found| found.trim() == name));
    let address = line.and_then(|line| line.split(' ').next()).ok_or_else(|| format!("no {name}: {symbols}"))?;
    let text = run(binary, &[&["c", address], options].concat())?;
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
fn an_int_in_the_place_of_a_double_is_the_argument_itself() -> Test {
    for binary in [X87, SSE] {
        has(binary, "both", &["= first((v_1 ^ 5), ", "(v_1 + 8))"])?;
        let code = code(binary, "both")?;
        assert!(!code.contains("slot_8"), "{code}");
        has(binary, "mix", &["whole(arg_0, v_1, arg_0)", "(i32)pick((v_1 >> 3), fp_"])?;
    }
    Ok(())
}

#[test]
fn a_value_saved_behind_the_arguments_is_none_of_them() -> Test {
    has(X87, "keep", &["slot_1c = arg_4;", "= pick(v_2, fp_40141a, arg_4);", "+ (f80)slot_1c)"])?;
    // Nothing says how many arguments this callee takes.
    has(REUSE, "saved", &["slot_4 = arg_0;", "(3)", "+ slot_4)"])
}

#[test]
fn a_choice_of_two_addresses_types_the_parameters() -> Test {
    for binary in [X87, SSE] {
        has(binary, "choose", &["choose(f64 arg_0, f64 arg_2, unk32 arg_4)", "(arg_4 == 3 ? &arg_2 : &arg_0)"])?;
    }
    has(X87, "chosen", &["return choose(arg_2, arg_0, (arg_4 + 1));"])?;
    has(
        SSE,
        "chosen",
        &["f64 fp_4014c3 = arg_2;", "f64 fp_4014c9 = arg_0;", "choose(fp_4014c3, fp_4014c9, (arg_4 + 1))"],
    )
}

#[test]
fn a_call_that_is_stored_for_another_one_runs_once() -> Test {
    has(REUSE, "once", &["u32 ret_401331 = next(); slot_0 = ret_401331;", "return two(ret_401331, 7);"])
}

#[test]
fn a_second_use_of_a_register_keeps_the_first_value() -> Test {
    // `xchg` in front of a call that leaves both registers alone.
    has(REUSE, "turned", &["((two(1, 5) - v_2) * v_1)", "v_2 = arg_1;", "v_1 = arg_0;"])?;
    // Another value in the register of the index.
    has(REUSE, "jump", &["usize old_40137a = v_1;", "switch (old_40137a)", "return (v_1 + 9);"])
}

#[test]
fn a_second_use_of_a_place_keeps_the_first_value() -> Test {
    has(REUSE, "placed", &["v_2 = arg_0;", "v_1 = arg_1; arg_0 = 7; return ((v_1 - v_2) + arg_0);"])?;
    // The code jumps behind the store, with an address that it has from the table before.
    let parts = ["u32 old_4014b0 = slot_m4; slot_m4 = 5; switch (old_4014b0 & 3)", "return slot_m4;"];
    has(REUSE, "index", &parts)
}

#[test]
fn esp_can_move_between_a_control_word_and_its_use() -> Test {
    has(REUSE, "cut", &["slot_8 = (i32)real(arg_0, f32_from_bits(arg_2));"])
}

#[test]
fn a_control_word_can_wait_in_a_register_over_a_call() -> Test {
    has(REUSE, "held", &["v_2 = two(9, 2);", "slot_8 = (i32)real(arg_0, f32_from_bits(arg_2));"])
}

#[test]
fn a_control_word_that_the_code_also_reads_has_a_value() -> Test {
    has(REUSE, "bytes", &["slot_6 = fnstcw();", "slot_8 = (i32)arg_0;"])
}

#[test]
fn esp_can_move_between_the_copy_of_a_double_and_its_use() -> Test {
    has(REUSE, "halves", &["f80 halves(f64 arg_0)", "f64 slot_0;", "return slot_0;"])
}

#[test]
fn a_sum_with_a_slot_of_64_bits_has_32() -> Test {
    has(REUSE, "less", &["return (u32)(arg_3 + slot_0) > slot_8;"])
}

#[test]
fn a_long_double_that_is_pushed_is_one_argument() -> Test {
    has(PUSHED, "room", &["return pick(arg_0, arg_6, f80_from_bits(slot_m10, slot_m8));"])?;
    // Two pushes that only make room, and say nothing of `rsi`.
    has(PUSHED, "spare", &["f32 spare(f80 arg_6, f32 arg_f0, f32 arg_f1)", "return least(arg_6, arg_f0, arg_f1);"])
}

#[test]
fn a_float_parameter_can_be_the_result() -> Test {
    has(PUSHED, "least", &["f32 least(f80 arg_6, f32 arg_f0, f32 arg_f1)", "arg_f0 = arg_f1;", "return arg_f0;"])
}

#[test]
fn a_call_with_a_number_runs_before_a_load_in_the_same_expression() -> Test {
    has(PUSHED, "weigh", &["= mean(arg_f0); return (fp_", "* *(f64 *)("])
}

#[test]
fn a_complement_is_cut_to_the_width_that_the_code_reads() -> Test {
    has(PUSHED, "mask", &["((u16)(~(arg_0 < 4 ? 0xffffffff : 0)) + arg_1)"])
}

#[test]
fn a_result_stays_in_eax_over_a_call_that_does_not_use_it() -> Test {
    has(PUSHED, "count", &["u32 count(", "return v_1;"])?;
    has(PUSHED, "caller", &["+ 2"])
}

#[test]
fn a_division_in_one_arm_of_a_switch_does_not_take_the_value_of_another() -> Test {
    has(PUSHED, "level", &["case 0 (0x0): v_1 = (arg_0 >> 7);", "case 1 (0x1): v_1 = (v_1 / 11);"])
}

#[test]
fn a_division_behind_a_label_has_the_value_of_all_ways_to_it() -> Test {
    let code = code_with(PUSHED, "share", &["--goto"])?;
    assert!(code.contains("v_1 = (arg_0 >> 7); L_") && code.contains("u32 v_5 = (v_1 % 11);"), "{code}");
    assert!(!code.contains("1408"), "{code}");
    has(PUSHED, "share", &["u32 v_5 = (v_1 % 11);"])
}

#[test]
fn a_float_stays_in_xmm0_over_a_call_that_takes_it() -> Test {
    has(PUSHED, "stays", &["f64 zmm0;", "v_1 = f32_bits(zmm0);", "mean(zmm0)"])?;
    // Above that block stands a call with a double as its result.
    has(PUSHED, "far", &["f64 zmm0;", "v_1 = f32_bits(zmm0);", "mean(zmm0)"])
}

#[test]
fn a_jump_with_a_condition_returns_all_that_the_other_function_does() -> Test {
    has(PUSHED, "either", &["unk64 either(", "return sum(arg_0, arg_1);", "return v_1;"])
}

#[test]
fn a_place_has_an_int_and_then_all_of_an_xmm_register() -> Test {
    let parts = ["unk64 slot_10;", "slot_10 = arg_0;", "slot_10 = f64_bits((", "> f64_from_bits(slot_10))"];
    has(PUSHED, "apart", &parts)
}

#[test]
fn a_call_runs_once_when_its_argument_changes_in_front_of_the_jump() -> Test {
    let code = code(PUSHED, "again")?;
    assert_eq!(code.matches("sum(").count(), 1, "{code}");
    has(PUSHED, "again", &["= sum(arg_0, v_1); v_1 = *(u32 *)(arg_1 + 4); if (var >= ret_"])
}

#[test]
fn a_table_of_numbers_that_starts_like_a_text_is_an_address() -> Test {
    let code = code(PUSHED, "picked")?;
    assert!(code.contains("ptr_1 = 0x20019c;") && !code.contains('"'), "{code}");
    Ok(())
}

#[test]
fn the_index_of_a_switch_in_a_loop_is_known_when_its_table_is_read_in_front_of_it() -> Test {
    has(PUSHED, "turns", &["i64 v_6 = (arg_0 & 3); usize v_4 = v_6;", "switch (v_4) {"])
}

#[test]
fn a_conditional_move_reads_the_comparison_of_the_block_before() -> Test {
    has(PUSHED, "limit", &["u32 v_3 = (v_1 < v_2 ? v_1 : 11); v_2 = ((i16)arg_1 + 255); v_1 = v_3;"])
}

#[test]
fn a_global_without_a_type_keeps_the_sign_of_the_load() -> Test {
    has(PUSHED, "signed", &["return ((i64)(i32)var * 1000);"])
}

#[test]
fn a_shift_of_a_byte_takes_a_byte_of_a_constant() -> Test {
    has(PUSHED, "shifted", &["return (245 >> 7);"])
}

#[test]
fn a_variable_has_all_the_bits_that_a_jump_tests() -> Test {
    has(PUSHED, "tested", &["u32 v_1 = (arg_0 << 10); if (v_1 == 0) {", "v_1 = *(u8 *)(arg_1);"])
}

#[test]
fn a_parameter_has_the_width_of_what_is_stored_in_its_place() -> Test {
    has(REUSE, "replaced", &["replaced(unk32 arg_0, unk32 arg_1)", "= (u16)arg_0;", "arg_0 = v_1;"])
}

#[test]
fn a_pointer_is_a_number_for_bts_and_for_shifts() -> Test {
    has(PUSHED, "marked", &["return (v_1 ^ ((usize)arg_0 | 0x100000000000));"])?;
    has(PUSHED, "doubled", &["return (((usize)ptr_1 << 1) + *(u64 *)(arg_1));"])?;
    has(PUSHED, "joined", &["((usize)(arg_1 >= arg_2 ? arg_2 : arg_0) | var)"])?;
    has(PUSHED, "wrapped", &["((usize)ptr_1 / 7) * 7"])
}

#[test]
fn a_register_that_only_gets_0_is_a_float_where_a_call_takes_it() -> Test {
    has(PUSHED, "none", &["f32 zmm1;", "zmm1 = 0;", "return least(arg_6, zmm0, zmm1);"])
}
