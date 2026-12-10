/*
 * XRef — AArch64: immediates, with movz/movk sequences combined into the value they build
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! An A64 instruction holds at most sixteen bits of a value, so a wider constant is built in a
//! register by `movz` (or `movn`, or `orr` from the zero register) and up to three `movk`. The
//! sequence is one value, the way `movabs` is on x86-64: it is reported once, at the instruction
//! completing it. Registers holding a built value are followed through one function in address
//! order, so a `cmp` against such a register and a `str` of it name the value too. A register is
//! forgotten when another instruction writes it, by a call for `x0`-`x18`, and every register is
//! forgotten where a branch lands or after a jump or return.

use std::collections::HashSet;

use super::decode::Kind;
use super::flow::Fact;

/// How an instruction uses an immediate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// The instruction carries the value: a completed `movz`/`movk` sequence, an `add`, `sub`,
    /// logical or `fmov` immediate.
    Plain,
    /// A comparison: `cmp`/`cmn`/`tst`/`ccmp` with an immediate (`immediate`), or `cmp` with a
    /// register holding the value.
    Cmp { immediate: bool },
    /// A store of a register holding the value (`str wzr` stores zero).
    Store,
}

/// One immediate an instruction names, with the register text to show it under, if any.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Use {
    pub value: u64,
    pub role: Role,
    /// The register holding the value, for a sequence, a register `cmp` or a store.
    pub register: Option<(u8, bool)>,
}

const fn field(word: u32, low: u32, width: u32) -> u32 {
    (word >> low) & ((1 << width) - 1)
}

fn reg(word: u32, low: u32) -> u8 {
    u8::try_from(field(word, low, 5)).unwrap_or(31)
}

const fn width_mask(wide: bool) -> u64 {
    if wide { u64::MAX } else { 0xffff_ffff }
}

/// `DecodeBitMasks` of the logical immediates: the value `N:immr:imms` names.
pub const fn bitmask(n: u32, rotation: u32, ones_field: u32, wide: bool) -> Option<u64> {
    let length = if n == 1 {
        6
    } else {
        let low = !ones_field & 0x3f;
        if low == 0 {
            return None;
        }
        low.ilog2()
    };
    if length == 0 || (n == 1 && !wide) {
        return None;
    }
    let size = 1u32 << length;
    let levels = size - 1;
    let (set, rotate) = (ones_field & levels, rotation & levels);
    if set == levels {
        return None;
    }
    let element_mask = if size == 64 { u64::MAX } else { (1u64 << size) - 1 };
    let ones = (1u64 << (set + 1)) - 1;
    let element = if rotate == 0 { ones } else { ((ones >> rotate) | (ones << (size - rotate))) & element_mask };
    let mut value = 0;
    let mut at = 0;
    while at < 64 {
        value |= element << at;
        at += size;
    }
    Some(value & width_mask(wide))
}

/// `VFPExpandImm`: the bits of the float an `fmov` immediate names.
pub const fn float(imm8: u32, double: bool) -> u64 {
    let (sign, b6, mid, low) = ((imm8 >> 7) & 1, (imm8 >> 6) & 1, (imm8 >> 4) & 3, imm8 & 0xf);
    let (sign, b6, mid, low) = (sign as u64, b6 as u64, mid as u64, low as u64);
    if double {
        let ones = if b6 == 1 { 0xff } else { 0 };
        (sign << 63) | ((b6 ^ 1) << 62) | (ones << 54) | (mid << 52) | (low << 48)
    } else {
        let ones = if b6 == 1 { 0x1f } else { 0 };
        (sign << 31) | ((b6 ^ 1) << 30) | (ones << 25) | (mid << 23) | (low << 19)
    }
}

/// What one word does to a register's constant: `movz`, `movn`, `movk` or `mov` of a bitmask.
enum Build {
    Set { rd: u8, value: u64, wide: bool },
    Keep { rd: u8, shift: u32, part: u64, wide: bool },
}

fn build(word: u32) -> Option<Build> {
    let wide = field(word, 31, 1) == 1;
    if word & 0x1f80_0000 == 0x1280_0000 {
        let shift = 16 * field(word, 21, 2);
        let part = u64::from(field(word, 5, 16)) << shift;
        let rd = reg(word, 0);
        return match field(word, 29, 2) {
            0 => Some(Build::Set { rd, value: !part & width_mask(wide), wide }),
            2 => Some(Build::Set { rd, value: part, wide }),
            3 => Some(Build::Keep { rd, shift, part, wide }),
            _ => None,
        };
    }
    // orr rd, zr, #bitmask: `mov rd, #bitmask`.
    if word & 0x7f80_0000 == 0x3200_0000 && reg(word, 5) == 31 {
        let value = bitmask(field(word, 22, 1), field(word, 16, 6), field(word, 10, 6), wide)?;
        return Some(Build::Set { rd: reg(word, 0), value, wide });
    }
    None
}

/// Whether the word stores (a single register or a pair) rather than loads.
const fn is_store(word: u32) -> bool {
    let vector = field(word, 26, 1) == 1;
    if word & 0x3b00_0000 == 0x3800_0000 || word & 0x3b00_0000 == 0x3900_0000 {
        let opc = field(word, 22, 2);
        return if vector { opc & 1 == 0 } else { opc == 0 };
    }
    word & 0x3a00_0000 == 0x2800_0000 && field(word, 22, 1) == 0
}

/// The registers a store writes to memory, each with its width in bytes; vector stores are left
/// out.
fn stored(word: u32) -> Vec<(u8, u32)> {
    if field(word, 26, 1) == 1 || !is_store(word) {
        return Vec::new();
    }
    if word & 0x3a00_0000 == 0x2800_0000 {
        let bytes = if field(word, 31, 1) == 1 { 8 } else { 4 };
        return vec![(reg(word, 0), bytes), (reg(word, 10), bytes)];
    }
    vec![(reg(word, 0), 1 << field(word, 30, 2))]
}

/// The immediates of a word read alone: arithmetic, logical, compare and `fmov` forms.
fn alone(word: u32) -> Option<Use> {
    let wide = field(word, 31, 1) == 1;
    let plain = |value| Some(Use { value, role: Role::Plain, register: None });
    let compare = |value| Some(Use { value, role: Role::Cmp { immediate: true }, register: None });
    // add, adds, sub, subs (cmp and cmn with the zero register as the destination).
    if word & 0x1f80_0000 == 0x1100_0000 {
        let value = u64::from(field(word, 10, 12)) << (12 * field(word, 22, 1));
        let flags = field(word, 29, 1) == 1;
        return match (flags && reg(word, 0) == 31, field(word, 30, 1) == 1) {
            (true, true) => compare(value),
            (true, false) => compare(value.wrapping_neg() & width_mask(wide)),
            (false, _) => plain(value),
        };
    }
    // and, orr, eor, ands (tst with the zero register as the destination).
    if word & 0x1f80_0000 == 0x1200_0000 {
        let value = bitmask(field(word, 22, 1), field(word, 16, 6), field(word, 10, 6), wide)?;
        if field(word, 29, 2) == 3 && reg(word, 0) == 31 {
            return compare(value);
        }
        return plain(value);
    }
    // ccmp with an immediate.
    if word & 0x7fe0_0c10 == 0x7a40_0800 {
        return compare(u64::from(field(word, 16, 5)));
    }
    // fmov sd, #imm.
    if word & 0xff20_1fe0 == 0x1e20_1000 && field(word, 22, 2) < 2 {
        return plain(float(field(word, 13, 8), field(word, 22, 2) == 1));
    }
    None
}

/// Every immediate the instructions of one function name, one list per fact.
pub fn uses(facts: &[Fact]) -> Vec<Vec<Use>> {
    let landing: HashSet<u64> = facts.iter().filter_map(Fact::target).collect();
    let mut held: [Option<u64>; 32] = [None; 32];
    let mut out: Vec<Vec<Use>> = Vec::with_capacity(facts.len());
    // The fact that last built each register's value.
    let mut building: [Option<usize>; 32] = [None; 32];
    let mut fresh = true;
    for (index, fact) in facts.iter().enumerate() {
        if fresh || landing.contains(&fact.ip) {
            held = [None; 32];
            building = [None; 32];
        }
        let word = fact.word;
        let read = |register: u8| if register == 31 { Some(0) } else { held[usize::from(register)] };
        let mut found: Vec<Use> = alone(word).into_iter().collect();
        // cmp and cmn against a register holding a value (no shift).
        if word & 0x1f20_0000 == 0x0b00_0000 && field(word, 29, 1) == 1 && reg(word, 0) == 31 {
            let (rm, wide) = (reg(word, 16), field(word, 31, 1) == 1);
            if field(word, 10, 6) == 0
                && rm != 31
                && let Some(value) = read(rm)
            {
                let value = if field(word, 30, 1) == 1 { value } else { value.wrapping_neg() } & width_mask(wide);
                found.push(Use { value, role: Role::Cmp { immediate: false }, register: Some((rm, wide)) });
            }
        }
        for (register, bytes) in stored(word) {
            if let Some(value) = read(register) {
                let mask = if bytes >= 8 { u64::MAX } else { (1u64 << (bytes * 8)) - 1 };
                found.push(Use { value: value & mask, role: Role::Store, register: Some((register, bytes >= 8)) });
            }
        }
        // What the word does to the registers.
        match (build(word), fact.kind) {
            (Some(Build::Set { rd, value, wide }), _) => {
                set(&mut held, rd, Some(value));
                found.push(Use { value, role: Role::Plain, register: Some((rd, wide)) });
            }
            (Some(Build::Keep { rd, shift, part, wide }), _) => {
                let value = held[usize::from(rd.min(30))]
                    .filter(|_| rd != 31)
                    .map(|old| ((old & !(0xffff << shift)) | part) & width_mask(wide));
                set(&mut held, rd, value);
                if let Some(value) = value {
                    found.push(Use { value, role: Role::Plain, register: Some((rd, wide)) });
                }
            }
            (None, Kind::Call(_) | Kind::IndirectCall(_)) => {
                for register in (0..=18).chain([30]) {
                    set(&mut held, register, None);
                }
            }
            (None, Kind::Adr { rd, .. } | Kind::Adrp { rd, .. } | Kind::AddImm { rd, .. }) => set(&mut held, rd, None),
            (None, Kind::Memory { load, rt, .. } | Kind::Literal { load, rt, .. }) if load => set(&mut held, rt, None),
            (None, Kind::Other { rd, rd2, writeback }) => {
                let written = if is_store(word) { [None, None, writeback] } else { [Some(rd), rd2, writeback] };
                for register in written.into_iter().flatten() {
                    set(&mut held, register, None);
                }
            }
            _ => {}
        }
        // A register written by anything else holds no sequence being built.
        for (built, value) in building.iter_mut().zip(&held) {
            if value.is_none() {
                *built = None;
            }
        }
        fresh = matches!(fact.kind, Kind::Jump(_) | Kind::IndirectJump(_) | Kind::Return);
        out.push(found);
        // A sequence a later `movk` continues is not a value yet: compilers interleave two.
        if let Some(Build::Set { rd, .. } | Build::Keep { rd, .. }) = build(word)
            && rd < 31
        {
            if let Some(Build::Keep { .. }) = build(word)
                && let Some(earlier) = building[usize::from(rd)]
            {
                drop_partial(&mut out[earlier], rd);
            }
            building[usize::from(rd)] = Some(index);
        }
    }
    out
}

fn set(held: &mut [Option<u64>; 32], register: u8, value: Option<u64>) {
    if register < 31 {
        held[usize::from(register)] = value;
    }
}

/// Remove the sequence value register `rd` held before a `movk` changed it.
fn drop_partial(found: &mut Vec<Use>, rd: u8) {
    found.retain(|used| !(used.role == Role::Plain && used.register.is_some_and(|(register, _)| register == rd)));
}

/// The name of a register in its width.
pub fn register_name(register: u8, wide: bool) -> String {
    match (register, wide) {
        (31, true) => "xzr".to_owned(),
        (31, false) => "wzr".to_owned(),
        (number, true) => format!("x{number}"),
        (number, false) => format!("w{number}"),
    }
}

#[cfg(test)]
#[path = "imm_tests.rs"]
mod tests;
