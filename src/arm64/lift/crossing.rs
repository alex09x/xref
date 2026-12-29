/*
 * XRef — flags that one block of AArch64 code sets and another one reads
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! `cmp w9, #2; b.lo A; b.ne B`: the second jump stands in a block of its own and reads the flags of the same
//! comparison (#619). So a block starts with the comparison that the ones in front of it leave. When they leave several,
//! each of them gives the condition its value, under a name (`crate::joined_flags`).

use std::ops::Range;

use super::access::Regs;
use super::compare::{self, Comparison, Guard};
use super::{Line, state::State};
use crate::cfg::Block;

/// The comparison at the end of a block.
struct Left {
    flags: Option<Comparison>,
    joined: Option<u64>,
    guard: Option<Guard>,
    guard_reads: (Regs, bool, bool),
    /// The conditions that the code behind reads, by their codes.
    conditions: Vec<(u8, String)>,
}

impl Left {
    fn is_like(&self, other: &Self) -> bool {
        (&self.flags, self.joined, &self.guard) == (&other.flags, other.joined, &other.guard)
    }
}

/// The code of the two opposite ones, `code` and another, that has a name.
const fn named(code: u8) -> u8 {
    if matches!(code, 0 | 1 | 4..=7) { code & !1 } else { code | 1 }
}

/// The name of the condition `code` at the start of the block at `start`, with `!` for an opposite one.
pub fn joined(code: u8, start: u64) -> Option<String> {
    use iced_x86::ConditionCode as X86;
    let same = match code {
        0 => X86::e,
        1 => X86::ne,
        2 => X86::ae,
        3 => X86::b,
        4 => X86::s,
        5 => X86::ns,
        6 => X86::o,
        7 => X86::no,
        8 => X86::a,
        9 => X86::be,
        10 => X86::ge,
        11 => X86::l,
        12 => X86::g,
        13 => X86::le,
        _ => return None,
    };
    crate::joined_flags::condition(same, start)
}

/// The flags between the blocks of a function.
pub struct Crossing {
    /// The condition codes that the code behind each block reads from the flags at its end, a bit for each.
    pub codes: Vec<u16>,
    /// The blocks that run right before each one.
    before: Vec<Vec<usize>>,
    /// The codes that each block and those behind it read from the flags at its start.
    entry: Vec<u16>,
    left: Vec<Option<Left>>,
}

impl Crossing {
    pub fn new(lines: &[Line], blocks: &[Range<usize>], next: &dyn Fn(usize) -> Vec<usize>) -> Self {
        let count = blocks.len();
        let mut before = vec![Vec::new(); count];
        for block in 0..count {
            for next in next(block) {
                before[next].push(block);
            }
        }
        // What each block reads from the flags in front of it, and whether they reach its end.
        let own: Vec<(u16, bool)> = blocks
            .iter()
            .map(|block| {
                let (mut read, mut through) = (0, true);
                for instruction in lines[block.clone()].iter().filter_map(|line| line.instruction.as_ref()) {
                    if through {
                        read |= compare::codes_read(instruction);
                    }
                    through &= !compare::sets_flags(instruction.opcode);
                }
                (read, through)
            })
            .collect();
        let mut entry: Vec<u16> = own.iter().map(|&(read, _)| read).collect();
        let mut codes = vec![0; count];
        let mut open: Vec<usize> = (0..count).filter(|&block| entry[block] != 0).collect();
        while let Some(block) = open.pop() {
            for &last in &before[block] {
                codes[last] |= entry[block];
                let more = if own[last].1 { entry[last] | codes[last] } else { entry[last] };
                if more != entry[last] {
                    entry[last] = more;
                    open.push(last);
                }
            }
        }
        Self { codes, before, entry, left: blocks.iter().map(|_| None).collect() }
    }

    /// The blocks in an order where the ones that leave flags stand in front of those that read them, as far as loops
    /// allow it.
    pub fn order(&self) -> Vec<usize> {
        let count = self.before.len();
        let (mut order, mut done) = (Vec::with_capacity(count), vec![false; count]);
        while order.len() < count {
            let ready = |&block: &usize| {
                !done[block] && (self.entry[block] == 0 || self.before[block].iter().all(|&b| done[b]))
            };
            let Some(block) = (0..count).find(ready).or_else(|| (0..count).find(|&block| !done[block])) else { break };
            done[block] = true;
            order.push(block);
        }
        order
    }

    /// Gives `state` the comparison that `block`, at the address `start`, begins with; `blocks` are those that are done.
    pub fn enter(&self, (block, start): (usize, u64), state: &mut State, blocks: &mut [Option<Block>]) {
        let codes = self.entry[block];
        let left = self.before[block].iter().map(|&last| Some((last, self.left[last].as_ref()?)));
        let Some(left) = left.collect::<Option<Vec<_>>>().filter(|left| codes != 0 && !left.is_empty()) else { return };
        let first = left[0].1;
        if left.iter().all(|(_, other)| other.is_like(first)) {
            state.take_flags(first.flags.clone());
            state.joined = first.joined;
            (state.guard, state.guard_reads) = (first.guard.clone(), first.guard_reads);
            return;
        }
        for (last, left) in left {
            let Some(block) = &mut blocks[last] else { continue };
            let read = |code: u8| codes & (1 << code | 1 << (code ^ 1)) != 0;
            for (code, condition) in left.conditions.iter().filter(|(code, _)| read(*code)) {
                block.stmts.extend(joined(*code, start).map(|name| format!("{name} = {condition};")));
            }
        }
        state.joined = Some(start);
    }

    /// Notes the comparison that `state` has at the end of `block`.
    pub fn leave(&mut self, block: usize, state: &State) {
        let codes = self.codes[block];
        if codes == 0 || state.flags.is_none() && state.joined.is_none() {
            return;
        }
        let read: std::collections::BTreeSet<u8> = (0..14).filter(|code| codes & (1 << code) != 0).map(named).collect();
        self.left[block] = Some(Left {
            flags: state.flags.clone(),
            joined: state.joined,
            guard: state.guard.clone(),
            guard_reads: state.guard_reads,
            conditions: read.into_iter().map(|code| (code, compare::condition(state, code))).collect(),
        });
    }
}
