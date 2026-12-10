/*
 * XRef — AArch64 function signatures for `match` and `twins` (#347)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! An arm64 function's signature, read from [`crate::arm64::flow::facts`] the way
//! [`super::extract_one`] reads x86-64 code: an address an `adr`, `adrp` + `add`, load or literal
//! names is a panic location or a string (through a pointer slot), a `movz` gives an immediate,
//! and a load or store at an offset from a register other than the stack pointer a displacement.
//! Strings, locations and callees are the same in an x86-64 build of the same source, so `match`
//! pairs functions across the two architectures by them.

use std::hash::{DefaultHasher, Hash};
use std::ops::Range;

use super::{FnSig, code_hash, fnv1a, nontrivial_imm};
use crate::arm64::decode::Kind;
use crate::arm64::flow::facts;
use crate::graph::CallGraph;
use crate::image::{Image, Slot};
use crate::locations::Location;
use crate::source::location_at;

/// `movz` of a 32- or 64-bit register: its immediate shifted into place.
fn movz(word: u32) -> Option<u64> {
    (word & 0x7f80_0000 == 0x5280_0000).then(|| u64::from((word >> 5) & 0xffff) << (16 * ((word >> 21) & 3)))
}

/// One word into the code hash, with the addresses it names left out: a branch counts by its
/// offset in the function (or none when it leaves it), an address by its kind.
fn hash_word(word: u32, kind: Kind, f: &Range<u64>, h: &mut DefaultHasher) {
    match kind {
        Kind::Call(target) | Kind::Jump(target) | Kind::CondJump(target) => {
            (word >> 24).hash(h);
            f.contains(&target).then(|| target - f.start).hash(h);
        }
        Kind::Adrp { rd, .. } | Kind::Adr { rd, .. } => (word >> 24, rd).hash(h),
        Kind::Literal { .. } => (word >> 24).hash(h),
        _ => word.hash(h),
    }
}

pub(super) fn extract(image: &Image, all_locs: &[Location], graph: &CallGraph, f: &Range<u64>) -> FnSig {
    let mut locs: Vec<(String, u32)> = Vec::new();
    let mut loc_order = 0xcbf2_9ce4_8422_2325u64;
    let mut layout = 0xcbf2_9ce4_8422_2325u64;
    let (mut strings, mut imms, mut disps) = (Vec::new(), Vec::new(), Vec::new());
    let mut hasher = DefaultHasher::new();
    let found = image.code(f).map(|bytes| facts(bytes, f.start)).unwrap_or_default();
    for (count, fact) in found.iter().enumerate() {
        let count = count + 1;
        // An address completed in the low twelve bits hashes as `add` or the load it is.
        let named = fact.memory.is_some() && matches!(fact.kind, Kind::AddImm { .. } | Kind::Memory { .. });
        if named {
            (fact.word & 0xffc0_03ff).hash(&mut hasher);
        } else {
            hash_word(fact.word, fact.kind, f, &mut hasher);
        }
        layout = (layout ^ 4).wrapping_mul(0x0100_0000_01b3);
        if let Some(imm) = movz(fact.word)
            && nontrivial_imm(imm)
            && imms.len() < 64
            && !imms.contains(&imm)
        {
            imms.push(imm);
        }
        if let Kind::Memory { rn, offset, .. } = fact.kind
            && fact.memory.is_none()
            && rn != 31
            && (0x20..0x10_0000).contains(&offset)
            && disps.len() < 64
            && !disps.contains(&offset)
        {
            disps.push(offset);
        }
        let Some(place) = fact.memory else { continue };
        if let Some(loc) = location_at(all_locs, place) {
            let known = locs.iter().position(|(file, line)| file == &loc.file && *line == loc.line);
            let index = known.unwrap_or_else(|| {
                locs.push((loc.file.clone(), loc.line));
                locs.len() - 1
            });
            for part in [count as u64, index as u64] {
                loc_order = (loc_order ^ part).wrapping_mul(0x0100_0000_01b3);
            }
            continue;
        }
        let target = match image.slot(place) {
            Some(Slot::Pointer(t)) => t,
            Some(Slot::Import(_)) => continue,
            None => place,
        };
        if strings.len() < 64
            && let Some(text) = image.preview(target)
        {
            let h = fnv1a(text.as_bytes());
            if !strings.contains(&h) {
                strings.push(h);
            }
        }
    }
    let mut callees: Vec<u64> =
        graph.callees.get(&f.start).map(|v| v.iter().map(|(_, c)| *c).collect()).unwrap_or_default();
    callees.sort_unstable();
    callees.dedup();
    FnSig {
        range: f.clone(),
        locs,
        loc_order,
        layout,
        strings,
        imms,
        disps,
        callees,
        caller_files: Vec::new(),
        callee_files: Vec::new(),
        callee_imms64: Vec::new(),
        code_hash: code_hash::finish(&hasher, found.len()),
    }
}

#[cfg(test)]
mod tests {
    use super::movz;

    #[test]
    fn movz_reads_its_shifted_immediate() {
        // movz w0, #0x1234; movz x0, #0x1234, lsl #16; add x0, x0, #1.
        assert_eq!(movz(0x5282_4680), Some(0x1234));
        assert_eq!(movz(0xd2a2_4680), Some(0x1234_0000));
        assert_eq!(movz(0x9100_0400), None);
    }
}
