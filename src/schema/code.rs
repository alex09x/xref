/*
 * XRef — serde type shapes: one function's instructions, its blocks and the literals it loads
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

mod dominators;
mod flow;

pub use dominators::{Dominators, in_cycles};
pub use flow::Shut;

use std::collections::{HashMap, HashSet};
use std::ops::Range;

use iced_x86::{Code, FlowControl, Instruction, Mnemonic, OpKind, Register};

use super::strings::{Strings, exact_literal, is_wire_name};
use crate::image::Image;

/// Instructions looked at around a site.
const WINDOW: usize = 24;
/// The longest field or variant name read by a length set before its load.
const MAX_NAME: usize = 64;

/// A string literal a `lea` loads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Literal {
    /// Address of the `lea`.
    pub ip: u64,
    pub address: u64,
    pub text: String,
    /// The length was an immediate next to the `lea`; otherwise the text ends at the next datum.
    pub exact: bool,
}

pub struct Body {
    pub function: Range<u64>,
    pub listing: Vec<Instruction>,
    /// Addresses jumped to from inside the function, sorted.
    joins: Vec<u64>,
    /// The jumps through a table that are known, by the jump's index: the indices of the
    /// table's arms. Empty until `with_tables`.
    pub jumps: HashMap<usize, Vec<usize>>,
    /// Indices of the calls known never to come back. Empty until `with_dead_ends`.
    dead_ends: HashSet<usize>,
}

/// Addresses of the direct calls and tail jumps that leave the function at `start`.
pub fn calls(image: &Image, start: u64) -> Vec<u64> {
    let Some(function) = image.function_at(start) else { return Vec::new() };
    let mut targets = Vec::new();
    if let Some(code) = image.code(&function) {
        crate::scan::decode(code, function.start, |instruction| {
            if let Some(target) = crate::scan::branch_target(instruction).filter(|target| !function.contains(target)) {
                targets.push(target);
            }
        });
    }
    targets.sort_unstable();
    targets.dedup();
    targets
}

fn near_target(instruction: &Instruction) -> Option<u64> {
    matches!(instruction.flow_control(), FlowControl::UnconditionalBranch | FlowControl::ConditionalBranch)
        .then(|| crate::scan::branch_target(instruction))
        .flatten()
}

/// Whether the instruction's destination is `register`, in any width. A compare, a test or a
/// push only reads its first operand.
pub fn writes(instruction: &Instruction, register: Register) -> bool {
    let reads = matches!(instruction.mnemonic(), Mnemonic::Cmp | Mnemonic::Test | Mnemonic::Push | Mnemonic::Bt);
    !reads
        && instruction.op_count() > 0
        && instruction.op0_kind() == OpKind::Register
        && instruction.op0_register().full_register() == register
}

/// The constant an instruction leaves in its destination register.
pub fn constant(instruction: &Instruction) -> Option<u64> {
    match instruction.mnemonic() {
        Mnemonic::Xor
            if instruction.op1_kind() == OpKind::Register
                && instruction.op1_register() == instruction.op0_register() =>
        {
            Some(0)
        }
        Mnemonic::Mov
            if instruction.op0_register().size() >= 4
                && matches!(
                    instruction.op1_kind(),
                    OpKind::Immediate32 | OpKind::Immediate32to64 | OpKind::Immediate64 | OpKind::Immediate8to32
                ) =>
        {
            Some(instruction.immediate(1))
        }
        _ => None,
    }
}

/// The System V argument register before `register`.
pub fn argument_before(register: Register) -> Option<Register> {
    Some(match register.full_register() {
        Register::RSI => Register::RDI,
        Register::RDX => Register::RSI,
        Register::RCX => Register::RDX,
        Register::R8 => Register::RCX,
        Register::R9 => Register::R8,
        _ => return None,
    })
}

impl Body {
    /// The body made of `code`, placed at `start`.
    #[cfg(test)]
    pub fn from_code(code: &[u8], start: u64) -> Self {
        let mut listing = Vec::new();
        crate::scan::decode(code, start, |instruction| listing.push(*instruction));
        let end = listing.last().map_or(start, Instruction::next_ip);
        Self::of(&(start..end), listing)
    }

    pub fn new(image: &Image, function: &Range<u64>) -> Self {
        Self::of(function, super::strings::listing(image, function))
    }

    /// The body of `function`, whose instructions are `listing`.
    fn of(function: &Range<u64>, listing: Vec<Instruction>) -> Self {
        let mut joins: Vec<u64> = listing.iter().filter_map(near_target).filter(|t| function.contains(t)).collect();
        joins.sort_unstable();
        joins.dedup();
        Self { function: function.clone(), listing, joins, jumps: HashMap::new(), dead_ends: HashSet::new() }
    }

    /// Index of the instruction at `ip`.
    pub fn at(&self, ip: u64) -> Option<usize> {
        self.listing.binary_search_by_key(&ip, Instruction::ip).ok()
    }

    fn is_join(&self, index: usize) -> bool {
        self.listing.get(index).is_some_and(|i| self.joins.binary_search(&i.ip()).is_ok())
    }

    /// Indices before `at` in the same straight run of code, nearest first: the walk stops at a
    /// jump target, a branch, a call or a return.
    pub fn straight_before(&self, at: usize) -> impl Iterator<Item = usize> + '_ {
        (0..at).rev().take(WINDOW).take_while(move |&index| {
            !self.is_join(index + 1) && self.listing[index].flow_control() == FlowControl::Next
        })
    }

    /// First index of the block holding `at`: the nearest jump target or instruction after a
    /// jump or return at or before it.
    pub fn block_start(&self, at: usize) -> usize {
        let ends_block = |i: &Instruction| {
            matches!(
                i.flow_control(),
                FlowControl::UnconditionalBranch
                    | FlowControl::IndirectBranch
                    | FlowControl::Return
                    | FlowControl::ConditionalBranch
            )
        };
        (1..=at).rev().find(|&index| self.is_join(index) || ends_block(&self.listing[index - 1])).unwrap_or(0)
    }

    /// Last instructions of the blocks that enter the block starting at `start`: every jump to
    /// it, and the instruction before it when control falls through.
    pub fn entries_into(&self, start: usize) -> Vec<usize> {
        let Some(target) = self.listing.get(start).map(Instruction::ip) else { return Vec::new() };
        let mut entries: Vec<usize> =
            self.listing.iter().enumerate().filter(|(_, i)| near_target(i) == Some(target)).map(|(at, _)| at).collect();
        if start > 0
            && matches!(self.listing[start - 1].flow_control(), FlowControl::Next | FlowControl::ConditionalBranch)
        {
            entries.push(start - 1);
        }
        entries
    }

    /// The constant `register` holds at the call that follows `listing[at]`: set after it (one
    /// unconditional jump is followed) or in the straight run before it.
    pub fn constant_at_call(&self, at: usize, register: Register) -> Option<u64> {
        let mut index = at + 1;
        let mut jumped = false;
        let mut called = false;
        let mut set: Option<Option<u64>> = None;
        for _ in 0..WINDOW {
            let Some(instruction) = self.listing.get(index) else { break };
            match instruction.flow_control() {
                FlowControl::Call | FlowControl::IndirectCall => {
                    called = true;
                    break;
                }
                FlowControl::UnconditionalBranch if !jumped => {
                    jumped = true;
                    index = self.at(crate::scan::branch_target(instruction)?)?;
                    continue;
                }
                FlowControl::Next => {}
                _ => return None,
            }
            if writes(instruction, register) {
                set = Some(constant(instruction));
            }
            index += 1;
        }
        // No call was found: what the register holds further on is not what a call is given.
        if !called {
            return None;
        }
        if let Some(value) = set {
            return value;
        }
        let before = self.straight_before(at).find(|&index| writes(&self.listing[index], register))?;
        constant(&self.listing[before])
    }

    /// Every constant `register` may hold at the call that follows `listing[at]`: the one set
    /// next to it, or, when several branches share the call, the one each sets before jumping
    /// to it. `None` when any of them is not a constant.
    pub fn constants_at_call(&self, at: usize, register: Register) -> Option<Vec<u64>> {
        if let Some(value) = self.constant_at_call(at, register) {
            return Some(vec![value]);
        }
        let start = self.block_start(at);
        if (start..=at).any(|index| writes(&self.listing[index], register)) {
            return None;
        }
        let entries = self.entries_into(start);
        if entries.is_empty() {
            return None;
        }
        entries
            .into_iter()
            .map(|entry| {
                let falls = self.listing[entry].flow_control() == FlowControl::Next;
                let own = falls.then_some(entry).filter(|index| writes(&self.listing[*index], register));
                let set =
                    own.or_else(|| self.straight_before(entry).find(|index| writes(&self.listing[*index], register)))?;
                constant(&self.listing[set])
            })
            .collect()
    }

    /// Index of the instruction the branch at `listing[at]` jumps to.
    pub fn branch_index(&self, at: usize) -> Option<usize> {
        near_target(self.listing.get(at)?).and_then(|target| self.at(target))
    }

    /// The string literal loaded by the `lea` at `listing[at]`, when it loads one.
    pub fn literal(&self, strings: &Strings<'_>, at: usize) -> Option<Literal> {
        let lea = self.listing.get(at)?;
        if lea.code() != Code::Lea_r64_m || !lea.is_ip_rel_memory_operand() {
            return None;
        }
        let address = lea.ip_rel_memory_address();
        let image = strings.image;
        if image.function_at(address).is_some() || image.slot(address).is_some() {
            return None;
        }
        if let Some(text) = exact_literal(image, &self.listing, at) {
            return Some(Literal { ip: lea.ip(), address, text, exact: true });
        }
        let text = strings.literal(address).filter(|text| is_wire_name(text)).map(str::to_owned);
        let text =
            text.or_else(|| self.named_before(image, at)).or_else(|| strings.literal(address).map(str::to_owned))?;
        Some(Literal { ip: lea.ip(), address, text, exact: false })
    }

    /// The name the `lea` at `listing[at]` loads when its length is the constant set just before
    /// it (`mov eax, 5; lea rdx, [name]`, the arm of a shared message): the last name of a pooled
    /// run of names has no next datum to end at.
    fn named_before(&self, image: &Image, at: usize) -> Option<String> {
        let lea = &self.listing[at];
        let before = self.listing.get(at.checked_sub(1)?)?;
        if self.is_join(at) || before.op0_kind() != OpKind::Register || writes(before, lea.op0_register()) {
            return None;
        }
        let len =
            constant(before).and_then(|len| usize::try_from(len).ok()).filter(|len| (1..=MAX_NAME).contains(len))?;
        let text = std::str::from_utf8(image.read(lea.ip_rel_memory_address(), len)?).ok()?;
        is_wire_name(text).then(|| text.to_owned())
    }

    /// The nearest literal loaded in the straight run before `at`, skipping `ignored` addresses.
    pub fn literal_before(&self, strings: &Strings<'_>, at: usize, ignored: &[u64]) -> Option<Literal> {
        self.straight_before(at)
            .filter_map(|index| self.literal(strings, index))
            .find(|literal| !ignored.contains(&literal.address))
    }
}
