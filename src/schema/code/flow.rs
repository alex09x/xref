/*
 * XRef — serde type shapes: where control goes inside one function
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A flood marks what control reaches from an instruction. Two things a listing alone does not
//! show decide where it may go: the arms of a jump table, and the calls that never come back.
//! After such a call the compiler lays out a block that is reached some other way:
//!
//! ```text
//! call handle_alloc_error      ; does not return
//! mov rsi, [rbx]               ; a block of its own, entered by a jump
//! ```

use std::collections::HashMap;

use iced_x86::{FlowControl, Mnemonic};

use super::{Body, near_target};
use crate::callee_meta::is_fn_noreturn;
use crate::image::Image;
use crate::tables::Table;

/// Instructions between the load of a table entry and the jump through it.
const LOAD_TO_JUMP: usize = 4;

/// One way of a branch that a flood is told not to take: the branch, and the index that way
/// goes to. `None` is the way out of the function.
pub type Shut = (usize, Option<usize>);

impl Body {
    /// The same body with the jumps through `tables` known: a flood goes on into the arms.
    pub fn with_tables(mut self, tables: &[Table]) -> Self {
        for table in tables {
            if let Some(through) = self.jump_through(table) {
                let arms = table.arms.iter().filter_map(|arm| self.at(*arm)).collect();
                self.jumps.insert(through, arms);
                self.joins.extend(&table.arms);
            }
        }
        self.joins.sort_unstable();
        self.joins.dedup();
        self
    }

    /// The same body with the calls that never come back known: a flood stops at one. Only a
    /// call followed by a jump target is looked at: after one that returns the code goes on.
    /// The padding that aligns the target may stand between the two.
    pub fn with_dead_ends(mut self, image: &Image) -> Self {
        let mut never: HashMap<u64, bool> = HashMap::new();
        for at in 0..self.listing.len() {
            let padding = |next: &usize| self.listing[*next].mnemonic() == Mnemonic::Nop && !self.is_join(*next);
            let ends_a_block =
                (at + 1..self.listing.len()).find(|next| !padding(next)).is_none_or(|next| self.is_join(next));
            if self.listing[at].flow_control() != FlowControl::Call || !ends_a_block {
                continue;
            }
            let Some(target) = crate::scan::branch_target(&self.listing[at]) else { continue };
            let callee = || image.function_at(target).filter(|function| function.start == target);
            if *never.entry(target).or_insert_with(|| callee().is_some_and(|function| is_fn_noreturn(image, &function)))
            {
                self.dead_ends.insert(at);
            }
        }
        self
    }

    /// Index of the indirect jump that follows the load of an entry of `table`.
    pub fn jump_through(&self, table: &Table) -> Option<usize> {
        let load = self.at(table.dispatch)?;
        let jumps = |at: &usize| self.listing[*at].flow_control() == FlowControl::IndirectBranch;
        (load..self.listing.len()).take(LOAD_TO_JUMP).find(jumps)
    }

    /// Whether control may leave the function at `listing[at]` the way a return does: a return,
    /// a jump out of the function (taken always or on a condition), or an indirect jump through
    /// no known table.
    pub fn leaves(&self, at: usize) -> bool {
        let instruction = &self.listing[at];
        match instruction.flow_control() {
            FlowControl::Return => true,
            FlowControl::IndirectBranch => !self.jumps.contains_key(&at),
            FlowControl::UnconditionalBranch | FlowControl::ConditionalBranch => {
                crate::scan::branch_target(instruction).is_some_and(|to| !self.function.contains(&to))
            }
            _ => false,
        }
    }

    /// Where control may go after `listing[at]`, the arms of a jump table aside: a flood adds
    /// the ones `jumps` knows.
    pub(super) fn successors(&self, at: usize) -> [Option<usize>; 2] {
        let instruction = &self.listing[at];
        let next = (at + 1 < self.listing.len()).then_some(at + 1);
        let target = || near_target(instruction).and_then(|target| self.at(target));
        match instruction.flow_control() {
            FlowControl::UnconditionalBranch => [target(), None],
            FlowControl::ConditionalBranch => [next, target()],
            FlowControl::Call if self.dead_ends.contains(&at) => [None, None],
            FlowControl::Next | FlowControl::Call | FlowControl::IndirectCall | FlowControl::XbeginXabortXend => {
                [next, None]
            }
            FlowControl::Return | FlowControl::IndirectBranch | FlowControl::Interrupt | FlowControl::Exception => {
                [None, None]
            }
        }
    }

    /// The instructions control may come to `listing[start]` from: the one before it when it
    /// goes on, every jump to it, and every jump through a known table that has it for an arm.
    pub fn predecessors(&self, start: usize) -> Vec<usize> {
        let comes = |at: &usize| {
            self.successors(*at).contains(&Some(start)) || self.jumps.get(at).is_some_and(|arms| arms.contains(&start))
        };
        (0..self.listing.len()).filter(comes).collect()
    }

    /// Every instruction control can reach after `listing[from]` without executing one of
    /// `avoiding`.
    pub fn flood(&self, from: usize, avoiding: &[usize]) -> Vec<bool> {
        self.flood_past(Some(from), avoiding, &[])
    }

    /// Every instruction control can reach after `listing[from]`, or from the function's entry
    /// without one, executing none of `avoiding` and taking none of the ways `shut`.
    pub fn flood_past(&self, from: Option<usize>, avoiding: &[usize], shut: &[Shut]) -> Vec<bool> {
        let Some(from) = from else {
            return self.spread(if self.listing.is_empty() { Vec::new() } else { vec![0] }, avoiding, shut);
        };
        let arms = self.jumps.get(&from).into_iter().flatten().copied();
        let open = |to: &usize| !shut.contains(&(from, Some(*to)));
        self.spread(self.successors(from).into_iter().flatten().filter(open).chain(arms).collect(), avoiding, shut)
    }

    /// Every instruction control can reach from `listing[at]`, itself included, without
    /// executing one of `avoiding`.
    pub fn flood_at(&self, at: usize, avoiding: &[usize]) -> Vec<bool> {
        self.spread(vec![at], avoiding, &[])
    }

    /// The same, taking none of the ways `shut`.
    pub fn flood_at_past(&self, at: usize, avoiding: &[usize], shut: &[Shut]) -> Vec<bool> {
        self.spread(vec![at], avoiding, shut)
    }

    /// Whether control leaves the function from one of the instructions `reached`, the ways
    /// `shut` aside.
    pub fn way_out(&self, reached: &[bool], shut: &[Shut]) -> bool {
        (0..reached.len()).any(|at| reached[at] && self.leaves(at) && !shut.contains(&(at, None)))
    }

    /// Every instruction control can reach from `listing[at]`, itself included, going through
    /// the tables of `jumps` in place of the body's own: a caller leaves one out to keep the
    /// arms of that table apart.
    pub fn flood_with(&self, at: usize, jumps: &HashMap<usize, Vec<usize>>) -> Vec<bool> {
        let mut reached = vec![false; self.listing.len()];
        let mut pending = vec![at];
        while let Some(at) = pending.pop() {
            if !std::mem::replace(&mut reached[at], true) {
                pending.extend(self.successors(at).into_iter().flatten());
                pending.extend(jumps.get(&at).into_iter().flatten().copied());
            }
        }
        reached
    }

    /// Every instruction control can reach from the function's entry without executing one of
    /// `avoiding`.
    pub fn flood_from_entry(&self, avoiding: &[usize]) -> Vec<bool> {
        self.flood_past(None, avoiding, &[])
    }

    /// Indices control reaches after `listing[from]` when it takes no conditional branch:
    /// fall-through and unconditional jumps are followed, for at most `limit` instructions.
    pub fn straight_after(&self, from: usize, limit: usize) -> Vec<usize> {
        let mut path = Vec::new();
        let mut at = from;
        while let Some(next) = self.successors(at)[0].filter(|next| path.len() < limit && !path.contains(next)) {
            path.push(next);
            at = next;
        }
        path
    }

    fn spread(&self, mut pending: Vec<usize>, avoiding: &[usize], shut: &[Shut]) -> Vec<bool> {
        let mut reached = vec![false; self.listing.len()];
        while let Some(at) = pending.pop() {
            if reached[at] || avoiding.contains(&at) {
                continue;
            }
            reached[at] = true;
            pending.extend(self.successors(at).into_iter().flatten().filter(|to| !shut.contains(&(at, Some(*to)))));
            pending.extend(self.jumps.get(&at).into_iter().flatten().copied());
        }
        reached
    }
}
