/*
 * XRef — AArch64: instructions with an immediate, field displacements and inline strings
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! The arm64 side of `imm`, `disp`, `const` and `istr`. Immediates come from [`super::imm`],
//! displacements from the load and store forms with an immediate offset: scaled and unscaled,
//! pre-indexed, and pairs, whose second register reads the field after the first. An offset
//! from `sp` or the frame pointer `x29` is a stack slot, and one completing an `adrp` page is a
//! global, so neither is a field.

use std::ops::Range;

use iced_x86::Register;
use rayon::prelude::*;

use super::decode::Kind;
use super::flow::Fact;
use super::imm::{Role, Use, register_name, uses};
use super::listing::function_facts;
use super::text::format;
use crate::image::Image;
use crate::inline::{InlineHit, chunk_mask, group};
use crate::scan::{DispHit, Hit, Query};

const fn field(word: u32, low: u32, width: u32) -> u32 {
    (word >> low) & ((1 << width) - 1)
}

fn signed(value: u32, bits: u32) -> i64 {
    let shift = 64 - bits;
    (i64::from(value) << shift) >> shift
}

/// Whether an immediate `use` answers `imm VALUE` with `--store` and `--cmp`.
const fn wanted(used: &Use, value: u64, store: bool, cmp: bool) -> bool {
    if used.value != value {
        return false;
    }
    match (store, cmp) {
        (true, true) => false,
        (true, false) => matches!(used.role, Role::Store),
        (false, true) => matches!(used.role, Role::Cmp { .. }),
        (false, false) => matches!(used.role, Role::Plain | Role::Cmp { immediate: true }),
    }
}

/// The text of an instruction naming an immediate, with the register value a sequence, a
/// register `cmp` or a store reads.
fn shown(fact: &Fact, used: &Use) -> String {
    let text = format(fact);
    match used.register {
        Some((register, wide)) if used.role != Role::Plain || (fact.word >> 23) & 0x3f == 0x25 => {
            format!("{text}  ; {} = {:#x}", register_name(register, wide), used.value)
        }
        _ => text,
    }
}

/// A memory access with an immediate offset from a register: the base, the offsets it reads or
/// writes (two for a pair), and whether it stores.
fn access(fact: &Fact) -> Option<(u8, Vec<i64>, bool)> {
    let word = fact.word;
    let vector = field(word, 26, 1) == 1;
    if let Kind::Memory { load, rn, offset, .. } = fact.kind {
        // prfm has no access.
        let prefetch = !vector && field(word, 30, 2) == 3 && field(word, 22, 2) == 2;
        return (!prefetch).then(|| (rn, vec![i64::try_from(offset).unwrap_or(0)], !load));
    }
    let base = u8::try_from(field(word, 5, 5)).unwrap_or(31);
    // ldur, stur and the pre-indexed forms (post-indexed ones access the base itself).
    if word & 0x3b20_0000 == 0x3800_0000 && matches!(field(word, 10, 2), 0 | 3) {
        let opc = field(word, 22, 2);
        let store = if vector { opc & 1 == 0 } else { opc == 0 };
        if !vector && field(word, 30, 2) == 3 && opc == 2 {
            return None;
        }
        return Some((base, vec![signed(field(word, 12, 9), 9)], store));
    }
    // ldp, stp and their non-temporal and pre-indexed forms.
    if word & 0x3a00_0000 == 0x2800_0000 && field(word, 23, 2) != 1 {
        let opc = field(word, 30, 2);
        let scale: i64 = if vector {
            4 << opc
        } else if opc >= 2 {
            8
        } else {
            4
        };
        let first = signed(field(word, 15, 7), 7) * scale;
        return Some((base, vec![first, first + scale], field(word, 22, 1) == 0));
    }
    None
}

/// Whether a fact answers `disp VALUE` with `--write` and `--lea`.
fn displaced(fact: &Fact, value: u64, write: bool, lea: bool) -> bool {
    if fact.memory.is_some() {
        return false;
    }
    let field_base = |base: u8| base != 31 && base != 29;
    if let Kind::AddImm { rn, value: added, .. } = fact.kind {
        return lea && field_base(rn) && added == value;
    }
    let Some((base, offsets, store)) = access(fact) else { return false };
    field_base(base)
        && offsets.iter().any(|&offset| offset.cast_unsigned() == value)
        && match (write, lea) {
            (false, false) => true,
            (true, _) => store,
            (false, true) => false,
        }
}

/// Every instruction of `functions` answering an `Imm` or `Disp` query, by address.
pub fn search_in(image: &Image, functions: &[Range<u64>], query: &Query) -> Vec<Hit> {
    let mut hits: Vec<Hit> = functions
        .par_iter()
        .flat_map_iter(|range| {
            let found = function_facts(image, range);
            let hit =
                |fact: &Fact, text| Hit { ip: fact.ip, function: range.clone(), memory: None, access: None, text };
            match *query {
                Query::Imm { value, store, cmp } => {
                    let all = uses(&found);
                    (found.iter().zip(all))
                        .filter_map(|(fact, used)| {
                            let used = used.into_iter().find(|used| wanted(used, value, store, cmp))?;
                            Some(hit(fact, shown(fact, &used)))
                        })
                        .collect::<Vec<_>>()
                }
                Query::Disp { value, write, lea } => (found.iter())
                    .filter(|fact| displaced(fact, value, write, lea))
                    .map(|fact| hit(fact, format(fact)))
                    .collect(),
                Query::Ref(_) | Query::Branch(_) => Vec::new(),
            }
        })
        .collect();
    hits.sort_by_key(|hit| hit.ip);
    hits.dedup_by_key(|hit| hit.ip);
    hits
}

/// `disp`: the field accesses of `functions` at any of `values`, by address.
pub fn disp(image: &Image, functions: &[Range<u64>], values: &[u64], write: bool, lea: bool) -> Vec<DispHit> {
    let mut hits: Vec<DispHit> = values
        .iter()
        .flat_map(|&value| {
            search_in(image, functions, &Query::Disp { value, write, lea }).into_iter().map(move |hit| DispHit {
                hit,
                offset: value,
                base: Register::None,
                stack: false,
                anchors: Vec::new(),
            })
        })
        .collect();
    hits.sort_by_key(|found| found.hit.ip);
    hits.dedup_by_key(|found| found.hit.ip);
    hits
}

/// Strings built by `movz`/`movk` into registers: the instructions completing each value whose
/// bytes, in memory order, hold part of `needle`, grouped like the x86-64 `movabs` stores.
pub fn inline(image: &Image, needle: &[u8]) -> Vec<InlineHit> {
    let mut hits: Vec<InlineHit> = image
        .functions
        .par_iter()
        .flat_map_iter(|range| {
            let found = function_facts(image, range);
            let mut pairs: Vec<(u64, u128)> = Vec::new();
            for (fact, used) in found.iter().zip(uses(&found)) {
                for used in used.iter().filter(|used| used.role == Role::Plain) {
                    let Some((_, wide)) = used.register else { continue };
                    let length = if wide { 8 } else { 4 };
                    let mask = chunk_mask(needle, &used.value.to_le_bytes()[..length]);
                    if mask != 0 {
                        pairs.push((fact.ip, mask));
                    }
                }
            }
            // Four instructions build each eight bytes, and a store follows.
            group(&pairs, range, needle.len().min(128), 160)
        })
        .collect();
    hits.sort_by_key(|hit| hit.ips[0]);
    hits
}

#[cfg(test)]
mod tests {
    use super::displaced;
    use crate::arm64::flow::facts;

    fn one(word: u32) -> crate::arm64::flow::Fact {
        facts(&word.to_le_bytes(), 0x1000)[0]
    }

    #[test]
    fn field_offsets_are_read_from_every_immediate_form() {
        // ldr w1, [x0, #0x48]; str w9, [x0, #0x4c]; ldur x1, [x0, #-8]; stp x1, x2, [x0, #0x40].
        assert!(displaced(&one(0xb940_4801), 0x48, false, false));
        assert!(!displaced(&one(0xb940_4801), 0x48, true, false));
        assert!(displaced(&one(0xb900_4c09), 0x4c, true, false));
        assert!(displaced(&one(0xf85f_8001), (-8i64).cast_unsigned(), false, false));
        assert!(displaced(&one(0xa904_0801), 0x48, true, false));
        // ldr x1, [sp, #0x48] is a stack slot; add x1, x0, #0x48 takes the field's address.
        assert!(!displaced(&one(0xf940_27e1), 0x48, false, false));
        assert!(displaced(&one(0x9101_2001), 0x48, false, true));
        assert!(!displaced(&one(0x9101_2001), 0x48, false, false));
    }
}
