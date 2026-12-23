/*
 * XRef — serde type shapes: the code that reads one field
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A derived visitor reads a field in two places. By key, every field's arm first refuses a
//! second copy of the key, and the message names the field:
//!
//! ```text
//! cmp qword ptr [slot], 0     ; the field was read before
//! jne duplicate               ; lea rax, [name]; "duplicate field `"
//! call <u32 as Deserialize>::deserialize
//! jmp next_key
//! ```
//!
//! By position, the visitor reports the index of the first element that is not there:
//!
//! ```text
//! call has_next
//! jne short                   ; mov edi, 2; lea rsi, [struct Order with 3 elements]
//! call <bool as Deserialize>::deserialize
//! ```
//!
//! The way each branch takes when nothing is wrong leads to the read of that field, and the read
//! ends where the next key or the next element is looked for.

use std::collections::BTreeMap;
use std::ops::Range;

use iced_x86::{FlowControl, Register};

use crate::schema::code::{Body, Dominators, argument_before, constant, writes};

/// Blocks walked back from a report to the branch that decides on it.
const BLOCKS_BACK: usize = 3;
/// Instructions walked back from a jump to the constant it passes on.
const CONSTANT_BACK: usize = 64;

/// The code that reads one field, or a function that reads one value.
pub struct Region {
    pub start: Vec<usize>,
    /// The instructions the read may execute.
    pub reached: Vec<bool>,
    /// Those of them the read goes on from, and not only to an error.
    pub onward: Vec<bool>,
    /// The code of other fields is reached too: only what comes first is surely of this one.
    pub spills: bool,
}

/// A branch and the way it takes when it does not go to the report.
type Decision = (usize, usize);

/// One visitor function with what the regions of its fields are worked out from.
pub struct Reads<'b> {
    body: &'b Body,
    before: Vec<Vec<usize>>,
    dominators: Dominators,
}

impl<'b> Reads<'b> {
    pub fn new(body: &'b Body) -> Self {
        Self { body, before: body.all_predecessors(), dominators: Dominators::new(body) }
    }

    /// The branches that decide whether the block at `block` runs: the ones that lead to it, or
    /// those that lead to the straight code before it.
    fn decisions(&self, block: usize, depth: usize) -> Vec<Decision> {
        let branches = |from: &&usize| self.body.listing[**from].flow_control() == FlowControl::ConditionalBranch;
        let own = self.before[block].iter().filter(branches);
        let own: Vec<Decision> = own
            .flat_map(|from| self.body.next_of(*from).filter(|other| *other != block).map(|other| (*from, other)))
            .collect();
        if !own.is_empty() || depth == 0 {
            return own;
        }
        let straight = self.before[block]
            .iter()
            .filter(|from| self.body.listing[**from].flow_control() != FlowControl::IndirectBranch);
        straight.flat_map(|from| self.decisions(self.body.block_start(*from), depth - 1)).collect()
    }

    /// The instructions of `reached` from which one of `ends` comes next, now or later.
    fn onward(&self, reached: &[bool], ends: &[usize]) -> Vec<bool> {
        let mut onward = vec![false; reached.len()];
        let mut pending: Vec<usize> = ends.iter().flat_map(|end| &self.before[*end]).copied().collect();
        while let Some(at) = pending.pop() {
            if reached[at] && !std::mem::replace(&mut onward[at], true) {
                pending.extend(&self.before[at]);
            }
        }
        onward
    }

    /// For each field, the code that reads it. `loads` are the `lea`s that pass the name of the field
    /// to a `duplicate field` report. The code ends where control comes back to an instruction every
    /// way to the field's arm goes through: the read of the next key. Where no such instruction was
    /// found it goes on into the checks of other fields, and is told apart.
    pub fn by_key(&self, loads: &[Vec<usize>]) -> Vec<Vec<Region>> {
        let checks = |loads: &Vec<usize>| -> Vec<Decision> {
            let blocks = loads.iter().map(|load| self.body.block_start(*load));
            blocks.flat_map(|block| self.decisions(block, BLOCKS_BACK)).collect()
        };
        let checks: Vec<Vec<Decision>> = loads.iter().map(checks).collect();
        let spills = |field: usize, region: &Region| {
            let others = checks.iter().enumerate().filter(|(other, _)| *other != field);
            others.flat_map(|(_, decisions)| decisions).any(|(branch, _)| region.reached[*branch])
        };
        let marked = |(field, decisions): (usize, &Vec<Decision>)| {
            let found = self.arms(decisions).into_iter();
            found.map(|region| Region { spills: spills(field, &region), ..region }).collect()
        };
        checks.iter().enumerate().map(marked).collect()
    }

    /// The code each of `decisions` leads to when nothing is wrong, up to the read of the next key.
    fn arms(&self, decisions: &[Decision]) -> Vec<Region> {
        decisions
            .iter()
            .map(|&(branch, other)| {
                let ends = self.dominators.above(branch);
                let reached = self.body.flood_at(other, &ends);
                let onward = self.onward(&reached, &ends);
                let returns = onward.contains(&true);
                Region {
                    start: vec![other],
                    onward: if returns { onward } else { reached.clone() },
                    reached,
                    spills: false,
                }
            })
            .collect()
    }

    /// The constant `register` holds when control leaves `listing[at]`.
    fn constant_after(&self, mut at: usize, register: Register) -> Option<usize> {
        for _ in 0..CONSTANT_BACK {
            if writes(&self.body.listing[at], register) {
                return constant(&self.body.listing[at]).and_then(|value| usize::try_from(value).ok());
            }
            let calls = matches!(self.body.listing[at].flow_control(), FlowControl::Call | FlowControl::IndirectCall);
            let ([before], false) = (self.before[at].as_slice(), calls) else { return None };
            at = *before;
        }
        None
    }

    /// The branches that find an element missing, with its index: the ones that lead to a use of
    /// the expecting text at `site`.
    fn missing(&self, site: usize) -> Vec<(usize, Decision)> {
        let Some(register) = argument_before(self.body.listing[site].op0_register()) else { return Vec::new() };
        let block = self.body.block_start(site);
        let of = |index: usize, block: usize| {
            self.decisions(block, BLOCKS_BACK).into_iter().map(move |decision| (index, decision))
        };
        let own = self.body.constant_at_call(site, register).and_then(|index| usize::try_from(index).ok());
        if let Some(index) = own {
            return of(index, block).collect();
        }
        let mut found = Vec::new();
        for from in &self.before[block] {
            let Some(index) = self.constant_after(*from, register) else { continue };
            if self.body.listing[*from].flow_control() == FlowControl::ConditionalBranch {
                let others = self.body.next_of(*from).filter(|other| *other != block);
                found.extend(others.map(|other| (index, (*from, other))));
            } else {
                found.extend(of(index, self.body.block_start(*from)));
            }
        }
        found
    }

    /// The checks for the element `index` after which it is read. An element is found missing
    /// early too, where the ones before it default: nothing is left to read them from.
    fn last(&self, checks: &BTreeMap<usize, Vec<Decision>>, index: usize) -> Vec<Decision> {
        let others = checks.iter().filter(|(other, _)| **other != index).flat_map(|(_, decisions)| decisions);
        let ends: Vec<usize> = others.map(|(branch, _)| *branch).collect();
        let own = &checks[&index];
        let leads: Vec<Vec<bool>> = own.iter().map(|(_, other)| self.body.flood_at(*other, &ends)).collect();
        let early = |at: usize| (0..own.len()).any(|later| leads[at][own[later].0] && !leads[later][own[at].0]);
        (0..own.len()).filter(|at| !early(*at)).map(|at| own[at]).collect()
    }

    /// The code before the check for the first element, and the code between the check for one
    /// element and the check for the next, with the elements in between: more than one where an
    /// element that defaults has no check of its own. `sites` are the uses of the expecting text of
    /// a type of `count` fields.
    pub fn by_position(&self, sites: &[usize], count: usize) -> (Option<Region>, Vec<(Range<usize>, Region)>) {
        let mut checks: BTreeMap<usize, Vec<Decision>> = BTreeMap::new();
        for (index, decision) in sites.iter().flat_map(|site| self.missing(*site)).filter(|(index, _)| *index < count) {
            checks.entry(index).or_default().push(decision);
        }
        let branches = |decisions: &[Decision]| decisions.iter().map(|(branch, _)| *branch).collect::<Vec<usize>>();
        let ahead = checks.values().next().map(|decisions| {
            let ends = branches(decisions);
            let reached = self.body.flood_from_entry(&ends);
            Region { start: vec![0], onward: self.onward(&reached, &ends), reached, spills: false }
        });
        let checks: BTreeMap<usize, Vec<Decision>> =
            checks.keys().map(|index| (*index, self.last(&checks, *index))).collect();
        let mut found = Vec::new();
        for (index, decisions) in &checks {
            let later = checks.range(index + 1..).next();
            let others = checks.iter().filter(|(other, _)| *other != index).flat_map(|(_, decisions)| decisions);
            // Its own check comes again only for the next value of the type.
            let ends: Vec<usize> = others.chain(decisions).map(|(branch, _)| *branch).collect();
            let start: Vec<usize> = decisions.iter().map(|(_, other)| *other).collect();
            let mut reached = vec![false; self.body.listing.len()];
            for at in &start {
                for (into, hit) in reached.iter_mut().zip(self.body.flood_at(*at, &ends)) {
                    *into |= hit;
                }
            }
            let onward = later.map_or_else(|| reached.clone(), |(_, next)| self.onward(&reached, &branches(next)));
            if onward.contains(&true) {
                let end = later.map_or(count, |(next, _)| *next);
                found.push((*index..end, Region { start, reached, onward, spills: false }));
            }
        }
        (ahead, found)
    }
}

impl Region {
    /// All of `body`, from its entry.
    pub fn whole(body: &Body) -> Self {
        let reached = body.flood_from_entry(&[]);
        Self { start: vec![0], onward: reached.clone(), reached, spills: false }
    }
}
