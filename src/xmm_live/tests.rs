/*
 * xref — Ultra blazing fast cross-references of an x86-64 ELF binary
 * Copyright (c) 2026 Alexander Panasenko
 *
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

use std::collections::HashMap;

use iced_x86::Register;

use super::{XmmLive, mentions, replace_ident};
use crate::cond::Flags;
use crate::expr::State;
use crate::sig::xmm::FloatParam;

fn live() -> XmmLive {
    let params = vec![FloatParam { index: 0, ty: "f64" }, FloatParam { index: 1, ty: "f32" }];
    XmmLive {
        after: HashMap::new(),
        writes: HashMap::new(),
        clobbers: HashMap::new(),
        params,
        masks: super::masks::Masks::default(),
        show_unread: false,
    }
}

fn state(regs: &[(Register, &str)]) -> State {
    State {
        homes: vec![(Register::ZMM0, "arg_f0".to_owned()), (Register::ZMM1, "arg_f1".to_owned())],
        regs: regs.iter().map(|(r, v)| (*r, (*v).to_owned())).collect(),
        ..State::default()
    }
}

#[test]
fn f64_abi_carry_assigns_only_live_changed_registers_to_their_homes() {
    let mut st = state(&[(Register::ZMM0, "fp_10"), (Register::ZMM2, "fp_14"), (Register::ZMM3, "fp_18")]);
    let mut lines = Vec::new();
    live().flush(&mut st, 0b0101, 0x20, &mut lines);
    assert_eq!(lines, vec!["arg_f0 = fp_10;", "zmm2 = fp_14;"], "xmm3 is dead and xmm1 unchanged");
    assert_eq!(st.reg(Register::ZMM0), "arg_f0");
    assert_eq!(st.reg(Register::ZMM3), "fp_18");
}

#[test]
fn f64_abi_carry_is_a_parallel_assignment() {
    // xmm2 holds the old xmm0 (a full-width copy), xmm0 a new value: copy xmm2 out first.
    let mut st = state(&[(Register::ZMM0, "fp_10"), (Register::ZMM2, "arg_f0")]);
    let mut lines = Vec::new();
    live().flush(&mut st, 0b0101, 0x20, &mut lines);
    assert_eq!(lines, vec!["zmm2 = arg_f0;", "arg_f0 = fp_10;"]);
    // A swap needs a snapshot of one side, typed like the parameter.
    let mut st = state(&[(Register::ZMM0, "arg_f1"), (Register::ZMM1, "arg_f0")]);
    let mut lines = Vec::new();
    live().flush(&mut st, 0b0011, 0x30, &mut lines);
    assert_eq!(lines, vec!["f64 fp_30_arg_f0 = arg_f0;", "arg_f0 = arg_f1;", "arg_f1 = fp_30_arg_f0;"]);
}

#[test]
fn f64_abi_carry_keeps_pending_flags_reading_the_old_value() {
    let mut st = state(&[(Register::ZMM0, "fp_14")]);
    st.flags = Some(Flags::float_cmp("arg_f0".to_owned(), "arg_f1".to_owned()));
    let mut lines = Vec::new();
    live().flush(&mut st, 0b0001, 0x18, &mut lines);
    assert_eq!(lines, vec!["f64 fp_18_arg_f0 = arg_f0;", "arg_f0 = fp_14;"]);
    let flags = st.flags.unwrap_or_default();
    assert_eq!((flags.lhs.as_str(), flags.rhs.as_str()), ("fp_18_arg_f0", "arg_f1"));
}

#[test]
fn f64_abi_identifier_matching_respects_word_boundaries() {
    assert!(mentions("(arg_f0 + 1.0)", "arg_f0"));
    assert!(!mentions("arg_f01 + xarg_f0", "arg_f0"));
    assert_eq!(replace_ident("arg_f0 * arg_f01 - arg_f0", "arg_f0", "t"), "t * arg_f01 - t");
}

/// Two functions without a float parameter or result (#430):
///
/// 0x1000 `loop_live`: `xmm0` is loaded before a loop that writes only `xmm1` and `xmm2`, and
/// stored after it. 0x1050 `join_void`: each arm loads `xmm0`, and it is stored after the join.
const NO_FLOAT_ABI: [(u64, &[u8]); 3] = [
    (
        0x1000,
        &[
            0x48, 0x83, 0xec, 0x28, 0xf3, 0x0f, 0x5a, 0x07, 0xf2, 0x0f, 0x11, 0x44, 0x24, 0x10, 0x31, 0xc0, 0xf3, 0x0f,
            0x5a, 0x54, 0x87, 0x04, 0xf2, 0x0f, 0x10, 0x4c, 0x24, 0x10, 0xf2, 0x0f, 0x5f, 0xca, 0xf2, 0x0f, 0x11, 0x4c,
            0x24, 0x10, 0x48, 0x83, 0xc0, 0x01, 0x39, 0xf0, 0x7c, 0xe2, 0xf2, 0x0f, 0x11, 0x44, 0x24, 0x18, 0xf2, 0x0f,
            0x10, 0x4c, 0x24, 0x10, 0xf2, 0x0f, 0x11, 0x0a, 0xf2, 0x0f, 0x10, 0x4c, 0x24, 0x18, 0xf2, 0x0f, 0x11, 0x4a,
            0x08, 0x48, 0x83, 0xc4, 0x28, 0xc3,
        ],
    ),
    (
        0x1050,
        &[
            0x48, 0x83, 0xec, 0x18, 0x85, 0xf6, 0x74, 0x07, 0xf2, 0x0f, 0x10, 0x47, 0x10, 0xeb, 0x05, 0xf2, 0x0f, 0x10,
            0x47, 0x18, 0xf2, 0x0f, 0x11, 0x44, 0x24, 0x08, 0xf2, 0x0f, 0x10, 0x07, 0x66, 0x0f, 0x2f, 0x44, 0x24, 0x08,
            0x76, 0x04, 0xf2, 0x0f, 0x11, 0x02, 0xf2, 0x0f, 0x10, 0x4c, 0x24, 0x08, 0xf2, 0x0f, 0x11, 0x4a, 0x08, 0x48,
            0x83, 0xc4, 0x18, 0xc3,
        ],
    ),
    // Calls join_void and leaves no use of its xmm0.
    (0x1090, &[0xe8, 0xbb, 0xff, 0xff, 0xff, 0x0f, 0x57, 0xc0, 0x31, 0xc0, 0xc3]),
];

fn pseudo_c(start: u64) -> String {
    let mut data = vec![0u8; 0x100];
    let mut functions = Vec::new();
    for (va, code) in NO_FLOAT_ABI {
        let at = usize::try_from(va - 0x1000).unwrap_or(0);
        data[at..at + code.len()].copy_from_slice(code);
        functions.push(va..va + code.len() as u64);
    }
    let segments = vec![crate::image::Segment { va: 0x1000, offset: 0, size: 0x100 }];
    let image = crate::image::Image { data, segments, functions, ..crate::image::Image::default() };
    crate::c::c_one(&image, &[], &crate::runtime::RuntimeMap::detect(&image), start, None, None)
        .map_or_else(|error| error, |(_, text)| text)
}

#[test]
fn a_value_read_after_a_loop_is_assigned_before_it_without_a_float_abi() {
    let text = pseudo_c(0x1000);
    let at = |needle: &str| text.find(needle).unwrap_or(usize::MAX);
    assert!(at("zmm0 = fp_1004;") < at("do {"), "{text}");
    assert!(at("slot_18 = zmm0;") > at("} while") && at("slot_18 = zmm0;") != usize::MAX, "{text}");
    // Rewritten before every read, the other two are carried nowhere.
    assert!(!text.contains("zmm1 =") && !text.contains("zmm2 ="), "{text}");
}

#[test]
fn a_value_set_in_both_arms_is_assigned_in_both_without_a_float_abi() {
    let text = pseudo_c(0x1050);
    let at = |needle: &str| text.find(needle).unwrap_or(usize::MAX);
    assert!(at("zmm0 = fp_1058;") < at("} else {") && at("} else {") < at("zmm0 = fp_105f;"), "{text}");
    assert!(at("zmm0 = fp_105f;") < at("slot_8 = zmm0;") && at("slot_8 = zmm0;") != usize::MAX, "{text}");
}
