/*
 * xref — Ultra blazing fast cross-references of an x86-64 ELF binary
 * Copyright (c) 2026 Alexander Panasenko
 *
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! What control flow a method's IL has: the edges into each instruction, the instructions that
//! something reaches, and the try statements with the place each goes on at.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ops::Range;

use super::super::il::{Clause, Handler, Instruction, Operand};
use super::iterator::YIELD_BREAK;

/// The clauses that share one try block: one statement of the code around them.
pub(super) struct Group<'c> {
    pub(super) try_range: Range<u32>,
    /// The try block and all its handlers and filters.
    pub(super) span: Range<u32>,
    pub(super) clauses: Vec<&'c Clause>,
    /// Where the statement goes on: right behind it when a `leave` goes there, else where most go.
    pub(super) exit: Option<u32>,
}

/// What the lifter knows about the whole method while it lifts one region.
pub(super) struct Flow<'c> {
    pub(super) code: &'c [Instruction],
    pub(super) groups: Vec<Group<'c>>,
    /// The number of edges into each instruction.
    pub(super) preds: HashMap<u32, usize>,
    /// Whether anything reaches each instruction of `code`.
    pub(super) live: Vec<bool>,
    clauses: &'c [Clause],
}

/// What a place that only returns gives back: nothing, or the local in a slot.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Returned {
    Nothing,
    Local(usize),
}

/// The local that `instruction` loads with the opcode `name`, or stores into, or takes the address of.
fn slot(instruction: &Instruction, name: &str) -> Option<usize> {
    let rest = instruction.name.strip_prefix(name)?;
    match instruction.operand {
        Operand::Var(slot) if rest.is_empty() || rest == ".s" => Some(usize::from(slot)),
        _ => rest.strip_prefix('.')?.parse().ok(),
    }
}

/// Whether control never goes from `name` to the next instruction.
fn ends_flow(name: &str) -> bool {
    matches!(
        name,
        "ret" | "throw" | "rethrow" | "endfinally" | "endfilter" | "br" | "br.s" | "leave" | "leave.s" | YIELD_BREAK
    )
}

/// Whether `instruction` ends a basic block.
pub(super) fn ends_block(instruction: &Instruction) -> bool {
    ends_flow(instruction.name) || matches!(instruction.operand, Operand::Target(_) | Operand::Targets(_))
}

/// The places `instruction` jumps to.
pub(super) fn targets(instruction: &Instruction) -> &[u32] {
    match &instruction.operand {
        Operand::Target(target) => std::slice::from_ref(target),
        Operand::Targets(list) => list,
        _ => &[],
    }
}

/// Where a handler's code begins: its filter for a filter clause.
const fn handler_start(clause: &Clause) -> u32 {
    match clause.handler {
        Handler::Filter(start) => start,
        _ => clause.handler_range.start,
    }
}

/// Which instructions of `code` something reaches: from the start, and in a handler from its try
/// block. Obfuscators put code between them that never runs (#460).
fn reached(code: &[Instruction], clauses: &[Clause]) -> Vec<bool> {
    let place = |offset: u32| code.binary_search_by_key(&offset, |instruction| instruction.offset).ok();
    let mut live = vec![false; code.len()];
    let mut entered = vec![false; clauses.len()];
    let mut open = vec![0];
    while let Some(mut index) = open.pop() {
        while let Some(instruction) = code.get(index)
            && !live[index]
        {
            live[index] = true;
            for (clause, seen) in clauses.iter().zip(&mut entered) {
                if !*seen && clause.try_range.contains(&instruction.offset) {
                    *seen = true;
                    open.extend(place(handler_start(clause)));
                    open.extend(place(clause.handler_range.start));
                }
            }
            open.extend(targets(instruction).iter().filter_map(|&target| place(target)));
            if ends_flow(instruction.name) {
                break;
            }
            index += 1;
        }
    }
    live
}

/// The instructions of a method without branches in the order they run, without `nop` and the
/// unconditional jumps between them: a stub behind a jump over dead code reads as the plain one
/// (#514). `None` when the code branches, loops or leaves its bounds.
pub(in crate::dotnet) fn straight(code: &[Instruction]) -> Option<Vec<&Instruction>> {
    let place = |offset: u32| code.binary_search_by_key(&offset, |instruction| instruction.offset).ok();
    let mut seen = vec![false; code.len()];
    let mut run = Vec::new();
    let mut index = 0;
    loop {
        let instruction = code.get(index)?;
        if std::mem::replace(seen.get_mut(index)?, true) {
            return None;
        }
        match instruction.name {
            "br" | "br.s" => {
                index = place(*targets(instruction).first()?)?;
                continue;
            }
            "nop" => {}
            _ if !targets(instruction).is_empty() => return None,
            _ => run.push(instruction),
        }
        if ends_flow(instruction.name) {
            return Some(run);
        }
        index += 1;
    }
}

impl<'c> Flow<'c> {
    pub(super) fn new(code: &'c [Instruction], clauses: &'c [Clause]) -> Self {
        let live = reached(code, clauses);
        let runs = || code.iter().enumerate().filter(|&(index, _)| live[index]);
        let mut preds: HashMap<u32, usize> = HashMap::new();
        for (index, instruction) in runs() {
            let unique: BTreeSet<&u32> = targets(instruction).iter().collect();
            for target in unique {
                *preds.entry(*target).or_default() += 1;
            }
            if !ends_flow(instruction.name)
                && let Some(next) = code.get(index + 1)
            {
                *preds.entry(next.offset).or_default() += 1;
            }
        }
        let mut flow = Self { code, groups: Vec::new(), preds, live, clauses };
        flow.groups = flow.statements();
        flow
    }

    /// The try statements of the method.
    fn statements(&self) -> Vec<Group<'c>> {
        let mut groups: Vec<Group<'c>> = Vec::new();
        for clause in self.clauses {
            let end = clause.handler_range.end.max(clause.try_range.end);
            if let Some(group) = groups.iter_mut().find(|group| group.try_range == clause.try_range) {
                group.clauses.push(clause);
                group.span.end = group.span.end.max(end);
            } else {
                let span = clause.try_range.start..end;
                groups.push(Group { try_range: clause.try_range.clone(), span, clauses: vec![clause], exit: None });
            }
        }
        for group in &mut groups {
            group.clauses.sort_by_key(|clause| handler_start(clause));
            let mut counts: BTreeMap<u32, usize> = BTreeMap::new();
            let mut returns: BTreeMap<u32, usize> = BTreeMap::new();
            for (index, instruction) in self.code.iter().enumerate() {
                if self.live[index]
                    && group.span.contains(&instruction.offset)
                    && instruction.name.starts_with("leave")
                    && let Operand::Target(target) = instruction.operand
                    && !group.span.contains(&target)
                    && self.stored_return(index).is_none()
                {
                    // A place that only returns prints as `return;` where the `leave` stands, so
                    // it is no reason to go on there (#516).
                    let only_returns = matches!(self.returned(instruction.offset, target), Some(Returned::Nothing));
                    *(if only_returns { &mut returns } else { &mut counts }).entry(target).or_default() += 1;
                }
            }
            if counts.is_empty() {
                counts = returns;
            }
            // A handler that leaves to the code right behind the statement ends there (#456).
            let behind = group.span.end;
            let most = |&(target, count): &(u32, usize)| (target == behind, count, std::cmp::Reverse(target));
            group.exit = counts.into_iter().max_by_key(most).map(|(target, _)| target);
        }
        groups
    }

    /// What the code at `target` returns when a `leave` at `from` goes there and it does nothing
    /// else. A `finally` on the way that changes the local runs before the local is read.
    pub(super) fn returned(&self, from: u32, target: u32) -> Option<Returned> {
        let start = self.code.binary_search_by_key(&target, |instruction| instruction.offset).ok()?;
        let mut rest = self.code[start..].iter().filter(|instruction| instruction.name != "nop");
        let first = rest.next()?;
        if first.name == "ret" {
            return Some(Returned::Nothing);
        }
        let local = slot(first, "ldloc")?;
        let changed = |clause: &Clause| {
            matches!(clause.handler, Handler::Finally | Handler::Fault)
                && clause.try_range.contains(&from)
                && !clause.try_range.contains(&target)
                && self.code.iter().any(|instruction| {
                    clause.handler_range.contains(&instruction.offset)
                        && ["stloc", "ldloca"].iter().any(|name| slot(instruction, name) == Some(local))
                })
        };
        (rest.next()?.name == "ret" && !self.clauses.iter().any(changed)).then_some(Returned::Local(local))
    }

    /// The local that the `leave` at `index` returns, when the instruction before it stores it.
    pub(super) fn stored_return(&self, index: usize) -> Option<usize> {
        let Operand::Target(target) = self.code[index].operand else { return None };
        let Some(Returned::Local(local)) = self.returned(self.code[index].offset, target) else { return None };
        let before = self.code[..index].iter().rev().find(|instruction| instruction.name != "nop")?;
        (slot(before, "stloc") == Some(local)).then_some(local)
    }

    /// The try statements directly in `range`, which is not one of their own try blocks.
    pub(super) fn outer(&self, range: &Range<u32>) -> Vec<&Group<'c>> {
        let inside: Vec<&Group<'c>> = self
            .groups
            .iter()
            .filter(|group| group.try_range != *range && group.span.start >= range.start && group.span.end <= range.end)
            .collect();
        let within = |a: &Range<u32>, b: &Range<u32>| a != b && b.start <= a.start && a.end <= b.end;
        inside.iter().copied().filter(|group| !inside.iter().any(|other| within(&group.span, &other.span))).collect()
    }
}
