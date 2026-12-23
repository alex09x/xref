/*
 * XRef — serde type shapes: the check for a null an optional value begins with
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! An `Option` is read by a visitor that takes anything, so no error names it. What shows it is
//! the look at the input for a null before the value is read:
//!
//! ```text
//! cmp r8d, 0x6e       ; JSON: `n`, then `ull`
//! cmp al, 0xc0        ; MessagePack: the marker of nil
//! cmp eax, 0x10       ; serde's own buffer of a value, by its tag: None (0x10), Some (0x11)
//! cmp eax, 0x11       ; and Unit (0x12), one after another
//! cmp eax, 0x12
//! ```
//!
//! Each is a test for equality. `MessagePack` is decoded by ranges that end at the same number
//! (`cmp al, 0xc0; jb`), and those say nothing.

use iced_x86::{ConditionCode, FlowControl, Instruction, Mnemonic, OpKind, Register};

use super::regions::Region;
use crate::schema::code::Body;

/// Instructions looked at after an `n` for the rest of `null`.
const IDENT: usize = 64;
/// Instructions looked at for the three tags of serde's buffer.
const TAGS: usize = 16;
/// Moves that may stand between a compare and its jump.
const MOVES: usize = 3;

/// The register an instruction compares with a number, and the number.
fn compared(ins: &Instruction) -> Option<(Register, u64)> {
    let immediate = matches!(ins.op1_kind(), OpKind::Immediate8 | OpKind::Immediate8to32 | OpKind::Immediate32);
    let register = ins.mnemonic() == Mnemonic::Cmp && ins.op0_kind() == OpKind::Register && immediate;
    let mask = if ins.op0_register().size() == 1 { 0xff } else { 0xffff_ffff };
    register.then(|| (ins.op0_register().full_register(), ins.immediate(1) & mask))
}

/// Where the jump on the compare at `at` goes when the two are equal, and when they are not.
fn ways(body: &Body, at: usize) -> Option<(usize, usize)> {
    let moves = |ins: &Instruction| {
        matches!(ins.mnemonic(), Mnemonic::Mov | Mnemonic::Movzx | Mnemonic::Lea | Mnemonic::Movups | Mnemonic::Movaps)
    };
    let jump = (at + 1..body.listing.len()).take(MOVES + 1).find(|next| !moves(&body.listing[*next]))?;
    let ins = &body.listing[jump];
    if ins.flow_control() != FlowControl::ConditionalBranch {
        return None;
    }
    let target = body.branch_index(jump)?;
    match ins.condition_code() {
        ConditionCode::e => Some((target, jump + 1)),
        ConditionCode::ne => Some((jump + 1, target)),
        _ => None,
    }
}

/// The next instruction on the way that takes no conditional branch.
fn onward(body: &Body, at: usize) -> Option<usize> {
    match body.listing.get(at)?.flow_control() {
        FlowControl::Next | FlowControl::ConditionalBranch => Some(at + 1),
        FlowControl::UnconditionalBranch => body.branch_index(at),
        _ => None,
    }
}

/// Whether the code from `at` on reads `ull` and nothing else.
fn reads_ull(body: &Body, at: usize) -> bool {
    let mut letters = Vec::new();
    let mut here = Some(at);
    for _ in 0..IDENT {
        let Some(place) = here.filter(|_| letters.len() < 3) else { break };
        let Some(ins) = body.listing.get(place) else { break };
        here = if let Some((_, letter)) = compared(ins) {
            letters.push(letter);
            ways(body, place).map(|(equal, _)| equal)
        } else {
            onward(body, place)
        };
    }
    letters == [0x75, 0x6c, 0x6c]
}

/// Whether the compare at `at` is the first of the three that tell a missing value, a present one
/// and a unit in serde's buffer.
fn tests_tags(body: &Body, at: usize) -> bool {
    let Some((register, _)) = compared(&body.listing[at]) else { return false };
    let mut tags = Vec::new();
    let mut here = Some(at);
    for _ in 0..TAGS {
        let Some(place) = here.filter(|_| tags.len() < 3) else { break };
        let Some(ins) = body.listing.get(place) else { break };
        here = match compared(ins) {
            Some((other, tag)) if other == register => {
                tags.push(tag);
                ways(body, place).map(|(_, unequal)| unequal)
            }
            _ => onward(body, place),
        };
    }
    tags.sort_unstable();
    tags == [0x10, 0x11, 0x12]
}

/// A check for a null: the compare, and where it goes when there is one.
pub struct Null {
    pub at: usize,
    pub equal: usize,
}

/// The checks for a null in `region`.
pub fn null_checks(body: &Body, region: &Region) -> Vec<Null> {
    let check = |at: usize| {
        let (_, number) = compared(&body.listing[at])?;
        let (equal, _) = ways(body, at)?;
        let null = match number {
            0x6e => reads_ull(body, equal),
            0xc0 => true,
            0x10..=0x12 => tests_tags(body, at),
            _ => false,
        };
        null.then_some(Null { at, equal })
    };
    (0..body.listing.len()).filter(|at| region.onward[*at]).filter_map(check).collect()
}
