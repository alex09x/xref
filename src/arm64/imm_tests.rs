/*
 * XRef — tests of the AArch64 immediates
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

use super::{Role, Use, bitmask, float, uses};
use crate::arm64::flow::facts;

fn found(words: &[u32]) -> Vec<Vec<Use>> {
    let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
    uses(&facts(&bytes, 0x1000))
}

#[test]
fn a_movz_movk_sequence_is_one_value_compared_and_stored() {
    // movz x8, #0xdef0; movk x8, #0x9abc, lsl #16; movk #0x5678, lsl #32; movk #0x1234, lsl #48;
    // cmp x0, x8; mov w9, #0x2a; str w9, [x0, #0x4c].
    let all = found(&[0xd29b_de08, 0xf2b3_5788, 0xf2ca_cf08, 0xf2e2_4688, 0xeb08_001f, 0x5280_0549, 0xb900_4c09]);
    assert!(all[0].is_empty() && all[1].is_empty() && all[2].is_empty(), "{all:?}");
    let value = 0x1234_5678_9abc_def0;
    assert_eq!(all[3], vec![Use { value, role: Role::Plain, register: Some((8, true)) }]);
    assert_eq!(all[4], vec![Use { value, role: Role::Cmp { immediate: false }, register: Some((8, true)) }]);
    assert_eq!(all[5][0].value, 0x2a);
    assert_eq!(all[6], vec![Use { value: 0x2a, role: Role::Store, register: Some((9, false)) }]);
}

#[test]
fn compare_logical_and_float_immediates_are_read() {
    // cmp w0, #0x3e8; and x0, x0, #1; fmov d0, #1.0; bl (forgets x9); str w9, [x0].
    let all = found(&[0x710f_a01f, 0x9240_0000, 0x1e6e_1000, 0x5280_0549, 0x9400_0010, 0xb900_0009]);
    assert_eq!(all[0][0], Use { value: 1000, role: Role::Cmp { immediate: true }, register: None });
    assert_eq!(all[1][0].value, 1);
    assert_eq!(all[2][0].value, 1f64.to_bits());
    assert!(all[5].is_empty(), "{all:?}");
}

#[test]
fn bitmasks_and_floats_expand() {
    assert_eq!(bitmask(1, 0, 0, true), Some(1));
    // 0x5555...: element size 2, one bit set.
    assert_eq!(bitmask(0, 0, 0b11_1100, true), Some(0x5555_5555_5555_5555));
    assert_eq!(bitmask(0, 0, 0b11_1100, false), Some(0x5555_5555));
    assert_eq!(float(0x70, false), u64::from(1f32.to_bits()));
    assert_eq!(float(0x00, true), 2f64.to_bits());
}
