/*
 * XRef — SSE, native helper and cases-file tests of the `run` interpreter
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

use std::collections::HashMap;

use super::super::alu::{CF, PF, ZF};
use super::super::batch;
use super::super::case::Case;
use super::super::exec::Emulator;
use super::super::fp::{self, Op};
use super::super::mapping::{IMPORT_BASE, Mapping, Region};
use super::super::stop::{Outcome, Reason};
use super::{CODE, DATA, GOT, RODATA, case, rax, reason, run};

const NAN: u64 = 0x7ff8_0000_0000_0000;
const DEFAULT_NAN: u64 = 0xfff8_0000_0000_0000;
const HIGH: u128 = 0xdead_beef_0000_0000_0000_0000_0000_0000;

fn bits(value: f64) -> u64 {
    value.to_bits()
}

fn xmm0(outcome: &Outcome) -> u128 {
    outcome.returned.unwrap_or_else(|| panic!("stopped: {:?}", outcome.stop)).xmm0
}

/// `xmm0=bits:` with `HIGH` in the upper half, to see a scalar form keep it.
fn with_high(value: f64) -> String {
    format!("xmm0=bits:{:#x}", HIGH | u128::from(bits(value)))
}

#[test]
fn emu_run_nan_operands_and_invalid_operations_follow_the_x86_rules() {
    let payload = 0x7ff8_0000_0000_1234;
    let snan = 0x7ff0_0000_0000_0001;
    assert_eq!(fp::binary::<f64>(Op::Add, payload, NAN), payload, "the first NaN operand wins");
    assert_eq!(fp::binary::<f64>(Op::Mul, bits(2.0), snan), snan | 1 << 51, "a signalling NaN is quieted");
    assert_eq!(fp::binary::<f64>(Op::Sub, bits(f64::INFINITY), bits(f64::INFINITY)), DEFAULT_NAN);
    assert_eq!(fp::binary::<f64>(Op::Div, bits(0.0), bits(-0.0)), DEFAULT_NAN);
    assert_eq!(fp::binary::<f64>(Op::Div, bits(1.0), bits(-0.0)), bits(f64::NEG_INFINITY));
    assert_eq!(fp::binary::<f32>(Op::Mul, 0x7f80_0000, 0), 0xffc0_0000);
    // min/max return the second operand on NaN and on equal zeros.
    assert_eq!(fp::binary::<f64>(Op::Min, payload, bits(1.0)), bits(1.0));
    assert_eq!(fp::binary::<f64>(Op::Min, bits(1.0), payload), payload);
    assert_eq!(fp::binary::<f64>(Op::Max, bits(0.0), bits(-0.0)), bits(-0.0));
    assert_eq!(fp::binary::<f64>(Op::Min, bits(-0.0), bits(0.0)), bits(0.0));
    assert_eq!(fp::sqrt::<f64>(bits(-1.0)), DEFAULT_NAN);
    assert_eq!(fp::sqrt::<f64>(bits(-0.0)), bits(-0.0));
}

#[test]
fn emu_run_conversions_saturate_to_the_indefinite_integer_and_round_to_even() {
    let indefinite = 1u64 << 63;
    for value in [f64::NAN, 1e19, 9_223_372_036_854_775_808.0, -9_223_372_036_854_777_856.0, f64::INFINITY] {
        assert_eq!(fp::to_int::<f64>(bits(value), 64, true), indefinite, "{value}");
    }
    assert_eq!(fp::to_int::<f64>(bits(-9_223_372_036_854_775_808.0), 64, true), indefinite, "i64::MIN itself");
    assert_eq!(fp::to_int::<f64>(bits(-1.9), 64, true), (-1i64).cast_unsigned());
    assert_eq!(fp::to_int::<f64>(bits(2.5), 64, false), 2);
    assert_eq!(fp::to_int::<f64>(bits(-3.5), 32, false), 0xffff_fffc);
    assert_eq!(fp::to_int::<f64>(bits(2_147_483_648.0), 32, true), 0x8000_0000);
    assert_eq!(fp::to_int::<f32>(u64::from(1.5f32.to_bits()), 32, false), 2);
    assert_eq!(fp::from_int::<f64>((1 << 53) + 1), bits(9_007_199_254_740_992.0));
    assert_eq!(fp::from_int::<f32>(16_777_217), u64::from(16_777_216f32.to_bits()));
    // NaN payloads move with the width change.
    assert_eq!(fp::widen(0xffc0_0001), 0xfff8_0000_2000_0000);
    assert_eq!(fp::narrow(0x7ff0_0000_2000_0000), 0x7fc0_0001);
    assert_eq!(fp::narrow(bits(1e300)), u64::from(f32::INFINITY.to_bits()));
}

#[test]
fn emu_run_compare_predicates_and_ucomisd_flags_cover_unordered() {
    let (one, two) = (bits(1.0), bits(2.0));
    let expected = [(0, false), (1, true), (2, true), (3, false), (4, true), (5, false), (6, false), (7, true)];
    for (imm, result) in expected {
        assert_eq!(fp::compare::<f64>(imm, one, two), result, "predicate {imm}");
        assert_eq!(fp::compare::<f64>(imm, one, NAN), matches!(imm, 3..=6), "predicate {imm} unordered");
    }
    // Equal operands (+0 and -0) and a greater one tell EQ, LT/LE and NLT/NLE apart.
    let equal = [true, false, true, false, false, true, false, true];
    let greater = [false, false, false, false, true, true, true, true];
    for (at, imm) in (0..8u64).enumerate() {
        assert_eq!(fp::compare::<f64>(imm, bits(0.0), bits(-0.0)), equal[at], "predicate {imm} equal");
        assert_eq!(fp::compare::<f64>(imm, two, one), greater[at], "predicate {imm} greater");
    }
    assert_eq!(fp::comis::<f64>(NAN, one), ZF | PF | CF);
    assert_eq!(fp::comis::<f64>(one, two), CF);
    assert_eq!(fp::comis::<f64>(two, one), 0);
    assert_eq!(fp::comis::<f64>(bits(0.0), bits(-0.0)), ZF);
    // ucomisd xmm0, xmm1; setp al; setb ah; sete dl; ret
    let code = [0x66, 0x0f, 0x2e, 0xc1, 0x0f, 0x9a, 0xc0, 0x0f, 0x92, 0xc4, 0x0f, 0x94, 0xc2, 0xc3];
    let outcome = run(&code, &case(&["xmm0=NaN", "xmm1=1"]));
    assert_eq!((rax(&outcome), outcome.returned.map(|r| r.rdx)), (0x0101, Some(1)));
    let outcome = run(&code, &case(&["xmm0=1", "xmm1=2"]));
    assert_eq!((rax(&outcome), outcome.returned.map(|r| r.rdx)), (0x0100, Some(0)));
}

#[test]
fn emu_run_scalar_forms_keep_the_upper_lane_and_conversions_write_registers() {
    // addsd xmm0, xmm1; ret
    let outcome = run(&[0xf2, 0x0f, 0x58, 0xc1, 0xc3], &case(&[&with_high(1.5), "xmm1=2.25"]));
    assert_eq!(xmm0(&outcome), HIGH | u128::from(bits(3.75)));
    // cvtsi2sd xmm0, rdi; ret
    let outcome = run(&[0xf2, 0x48, 0x0f, 0x2a, 0xc7, 0xc3], &case(&[&with_high(0.0), "rdi=0x20000000000001"]));
    assert_eq!(xmm0(&outcome), HIGH | u128::from(bits(9_007_199_254_740_992.0)));
    // cvttsd2si rax, xmm0; ret
    let convert = [0xf2, 0x48, 0x0f, 0x2c, 0xc0, 0xc3];
    assert_eq!(rax(&run(&convert, &case(&["xmm0=NaN"]))), 1 << 63);
    assert_eq!(rax(&run(&convert, &case(&["xmm0=-1.5"]))), (-1i64).cast_unsigned());
    // roundsd xmm0, xmm1, imm for each mode; with bit 2 set the MXCSR mode (nearest even) is
    // used whatever the low two bits say: 5 would round down and 7 toward zero.
    let modes = [
        (0, 2.5, 2.0),
        (1, -0.5, -1.0),
        (2, -0.5, -0.0),
        (3, -1.7, -1.0),
        (4, 3.5, 4.0),
        (5, 3.5, 4.0),
        (7, -1.5, -2.0),
    ];
    for (imm, input, expected) in modes {
        let code = [0x66, 0x0f, 0x3a, 0x0b, 0xc1, imm, 0xc3];
        let outcome = run(&code, &case(&[&format!("xmm1={input}")]));
        assert_eq!(xmm0(&outcome), u128::from(bits(expected)), "roundsd {imm} of {input}");
    }
}

#[test]
fn emu_run_shuffles_masks_and_misaligned_packed_operands() {
    // pshufd xmm0, xmm1, 0x4e (swap the quadwords); movmskpd eax, xmm0; ret
    let code = [0x66, 0x0f, 0x70, 0xc1, 0x4e, 0x66, 0x0f, 0x50, 0xc0, 0xc3];
    let outcome = run(&code, &case(&["xmm1=bits:0x8000000000000000_0000000000000001".replace('_', "").as_str()]));
    assert_eq!(xmm0(&outcome), 0x0000_0000_0000_0001_8000_0000_0000_0000);
    assert_eq!(rax(&outcome), 0b01);
    // movaps xmm0, [rdi]; ret at an address that is not 16-byte aligned
    let outcome = run(&[0x0f, 0x28, 0x07, 0xc3], &case(&["rdi=0x4008"]));
    assert_eq!(reason(&outcome), Reason::UnsupportedInstruction);
    // movsd xmm0, [rdi] clears the upper lane
    let outcome = run(&[0xf2, 0x0f, 0x10, 0x07, 0xc3], &case(&[&with_high(1.0), "rdi=0x3000"]));
    assert_eq!(xmm0(&outcome), u128::from(0x0707_0707_0707_0707u64));
}

/// Run `call [GOT]; ret` with the GOT slot naming `import`.
pub(super) fn call_import(import: &str, case: &Case) -> Outcome {
    let mut code = vec![0xff, 0x15];
    code.extend_from_slice(&u32::try_from(GOT - (CODE + 6)).unwrap().to_le_bytes());
    code.push(0xc3);
    let region = Region::owned;
    let mapping = Mapping::from_regions(
        vec![
            region(CODE, code, false, true),
            region(RODATA, b"seven\0".to_vec(), false, false),
            region(DATA, vec![0; 0x100], true, false),
            region(GOT, IMPORT_BASE.to_le_bytes().to_vec(), true, false),
        ],
        vec![(GOT, import.to_owned())],
    );
    Emulator::from_mapping(mapping, HashMap::new()).run(CODE, case, 100)
}

#[test]
fn emu_run_native_helpers_answer_libm_and_memory_imports() {
    for (name, input, expected) in [
        ("round", 2.5, 3.0),
        ("round", -0.5, -1.0),
        ("round", -0.4, -0.0),
        ("floor", -0.5, -1.0),
        ("ceil", -0.5, -0.0),
        ("trunc", -2.7, -2.0),
        ("fabs", -3.0, 3.0),
        ("sqrt", 2.0, std::f64::consts::SQRT_2),
    ] {
        let outcome = call_import(name, &case(&[&format!("xmm0={input}")]));
        assert_eq!(xmm0(&outcome), u128::from(bits(expected)), "{name}({input})");
    }
    let outcome = call_import("round", &case(&["xmm0=bits:0x7ff0000000000001"]));
    assert_eq!(xmm0(&outcome), 0x7ff8_0000_0000_0001, "round quiets a NaN and keeps its payload");
    let outcome = call_import("fmod", &case(&["xmm0=7.5", "xmm1=-2"]));
    assert_eq!(xmm0(&outcome), u128::from(bits(1.5)));
    let outcome = call_import("roundf", &case(&["xmm0=f32:-2.5"]));
    assert_eq!(xmm0(&outcome), u128::from((-3.0f32).to_bits()));
    let outcome = call_import("memcpy", &case(&["rdi=0x4010", "rsi=0x3000", "rdx=5"]));
    assert_eq!((rax(&outcome), outcome.writes), (0x4010, vec![(0x4010, b"seven".to_vec())]));
    assert_eq!(rax(&call_import("strlen", &case(&["rdi=0x3000"]))), 5);
    let outcome = call_import("memcmp", &case(&["rdi=0x3000", "rsi=0x4000", "rdx=3"]));
    assert_eq!(rax(&outcome), u64::from(u32::from(b's')));
    // Any other import still stops, and a stub wins over a helper.
    assert_eq!(reason(&call_import("exp", &case(&["xmm0=1"]))), Reason::UnstubbedCall);
    let mut stubbed = case(&["xmm0=2.5"]);
    stubbed.stub("round=xmm0:7").unwrap();
    assert_eq!(xmm0(&call_import("round", &stubbed)), u128::from(bits(7.0)));
}

#[test]
fn emu_run_cases_file_prints_one_line_per_case_and_reports_malformed_lines() {
    let mut emulator = Emulator::from_mapping(
        Mapping::from_regions(vec![Region::owned(CODE, vec![0x48, 0x8d, 0x04, 0x37, 0xc3], false, true)], Vec::new()),
        HashMap::new(),
    );
    // lea rax, [rdi + rsi]; ret, with rsi=100 as the default every case starts from.
    let defaults = case(&["rsi=100"]);
    let input = "{\"args\": {\"rdi\": 1}}\n\n{\"args\": [\"rdi=2\", \"rsi=0x10\"]}\nnot json\n{\"bogus\": 1}\n{}\n";
    let mut out = Vec::new();
    let failed = batch::run(&mut emulator, CODE, &defaults, &mut input.as_bytes(), 100, &mut out).unwrap();
    let lines: Vec<serde_json::Value> =
        String::from_utf8(out).unwrap().lines().map(|line| serde_json::from_str(line).unwrap()).collect();
    assert_eq!(failed, 2);
    let summary: Vec<(u64, &str, Option<&str>)> = lines
        .iter()
        .map(|line| (line["case"].as_u64().unwrap(), line["status"].as_str().unwrap(), line["rax"].as_str()))
        .collect();
    let expected = [
        (0, "returned", Some("0x65")),
        (1, "returned", Some("0x12")),
        (2, "error", None),
        (3, "error", None),
        (4, "returned", Some("0x64")),
    ];
    assert_eq!(summary, expected);
}

#[test]
fn emu_run_a_16_byte_store_that_runs_off_the_mapped_bytes_writes_none_of_them() {
    // movdqu [rdi], xmm0; ret with the 16 bytes from 8 below the end of the writable page.
    let start = DATA + 0x100 - 8;
    let outcome = run(&[0xf3, 0x0f, 0x7f, 0x07, 0xc3], &case(&[&format!("rdi={start:#x}"), "xmm0=1.5"]));
    assert_eq!(reason(&outcome), Reason::UnmappedWrite);
    assert!(outcome.writes.is_empty(), "{:?}", outcome.writes);
    // The same store inside the page is written whole.
    let inside = run(&[0xf3, 0x0f, 0x7f, 0x07, 0xc3], &case(&[&format!("rdi={DATA:#x}"), "xmm0=1.5"]));
    assert_eq!(inside.writes.first().map(|(at, bytes)| (*at, bytes.len())), Some((DATA, 16)));
}

#[test]
fn emu_run_haddpd_adds_the_high_lane_to_the_low_one() {
    // haddpd xmm0, xmm0; ret: of two NaNs the high lane's payload is the one kept.
    let (low, high) = (0x7ff8_0000_0000_0001_u64, 0x7ff8_0000_0000_0002_u64);
    let given = format!("xmm0=bits:{:#x}", u128::from(high) << 64 | u128::from(low));
    let sum = xmm0(&run(&[0x66, 0x0f, 0x7c, 0xc0, 0xc3], &case(&[&given])));
    assert_eq!(sum, u128::from(high) << 64 | u128::from(high));
}
