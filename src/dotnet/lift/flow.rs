/*
 * XRef — .NET method bodies as basic blocks for crate::cfg, with try regions as statements (#370)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Starting with v0.13.1 a method's IL is split into basic blocks at branch targets and after
//! every branch, `switch`, `leave`, `throw` and `ret`, and the blocks go through the structurer
//! the x86 and arm64 pseudo-C use. A try block and its handlers form one statement of the
//! enclosing code: each of their regions is lifted and structured on its own, a `leave` to the
//! place the whole statement continues at becomes the end of the region, and the statement then
//! jumps there. A value still on the stack where blocks join gets one temporary that each
//! incoming edge assigns; a block with one predecessor that falls into it takes the values as
//! they are.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ops::Range;

use super::super::il::{Clause, Handler, Instruction, Operand};
use super::idioms::is_temp;
use super::iterator::YIELD_BREAK;
use super::{Lifter, comparison, is_simple};
use crate::cfg::{Block, Term};

/// The clauses that share one try block: one statement of the code around them.
struct Group<'c> {
    try_range: Range<u32>,
    /// The try block and all its handlers and filters.
    span: Range<u32>,
    clauses: Vec<&'c Clause>,
    /// Where most `leave` instructions of the statement go: where it continues.
    exit: Option<u32>,
}

/// What the lifter knows about the whole method while it lifts one region.
struct Flow<'c> {
    code: &'c [Instruction],
    groups: Vec<Group<'c>>,
    /// The number of edges into each instruction.
    preds: HashMap<u32, usize>,
}

/// Whether control never goes from `name` to the next instruction.
fn ends_flow(name: &str) -> bool {
    matches!(
        name,
        "ret" | "throw" | "rethrow" | "endfinally" | "endfilter" | "br" | "br.s" | "leave" | "leave.s" | YIELD_BREAK
    )
}

/// Whether `instruction` ends a basic block.
fn ends_block(instruction: &Instruction) -> bool {
    ends_flow(instruction.name) || matches!(instruction.operand, Operand::Target(_) | Operand::Targets(_))
}

/// Where a handler's code begins: its filter for a filter clause.
const fn handler_start(clause: &Clause) -> u32 {
    match clause.handler {
        Handler::Filter(start) => start,
        _ => clause.handler_range.start,
    }
}

impl<'c> Flow<'c> {
    fn new(code: &'c [Instruction], clauses: &'c [Clause]) -> Self {
        let mut preds: HashMap<u32, usize> = HashMap::new();
        for (index, instruction) in code.iter().enumerate() {
            match &instruction.operand {
                Operand::Target(target) => *preds.entry(*target).or_default() += 1,
                Operand::Targets(list) => {
                    let unique: BTreeSet<&u32> = list.iter().collect();
                    for target in unique {
                        *preds.entry(*target).or_default() += 1;
                    }
                }
                _ => {}
            }
            if !ends_flow(instruction.name)
                && let Some(next) = code.get(index + 1)
            {
                *preds.entry(next.offset).or_default() += 1;
            }
        }
        let mut groups: Vec<Group<'c>> = Vec::new();
        for clause in clauses {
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
            for instruction in code.iter().filter(|instruction| group.span.contains(&instruction.offset)) {
                if instruction.name.starts_with("leave")
                    && let Operand::Target(target) = instruction.operand
                    && !group.span.contains(&target)
                {
                    *counts.entry(target).or_default() += 1;
                }
            }
            group.exit =
                counts.into_iter().max_by_key(|&(target, count)| (count, std::cmp::Reverse(target))).map(|(t, _)| t);
        }
        Self { code, groups, preds }
    }
}

impl Lifter<'_> {
    /// The structured statements of a method's code, indented two spaces a level.
    pub(super) fn lift_body(&mut self, code: &[Instruction], clauses: &[Clause]) -> Vec<String> {
        let Some(last) = code.last() else { return Vec::new() };
        let flow = Flow::new(code, clauses);
        let range = 0..last.offset + 1;
        // A first pass learns which values the edges into each join hand over; a slot that gets
        // the same plain name on every edge keeps that name instead of a temporary.
        self.region(&flow, range.clone(), Vec::new(), None);
        self.same = std::mem::take(&mut self.seen)
            .into_iter()
            .map(|(target, slots)| {
                let same = slots
                    .into_iter()
                    .map(|values| {
                        // A temporary of the first pass has another number in the second.
                        let only = values
                            .iter()
                            .next()
                            .filter(|value| values.len() == 1 && is_simple(value) && !is_temp(value));
                        only.cloned()
                    })
                    .collect();
                (target, same)
            })
            .collect();
        self.temps = 0;
        self.entry.clear();
        self.out.clear();
        self.stack.clear();
        self.region(&flow, range, Vec::new(), None)
    }

    /// The code in `range` structured, entered with `entry` on the stack; a jump to `exit` leaves
    /// through the end of the range.
    fn region(&mut self, flow: &Flow<'_>, range: Range<u32>, entry: Vec<String>, exit: Option<u32>) -> Vec<String> {
        let inside: Vec<&Group<'_>> = flow
            .groups
            .iter()
            .filter(|group| group.try_range != range && group.span.start >= range.start && group.span.end <= range.end)
            .collect();
        let outer: Vec<&Group<'_>> = inside
            .iter()
            .copied()
            .filter(|group| {
                !inside.iter().any(|other| {
                    other.span != group.span && other.span.start <= group.span.start && group.span.end <= other.span.end
                })
            })
            .collect();
        let group_at = |offset: u32| outer.iter().copied().find(|group| group.span.contains(&offset));
        let map = |target: u32| {
            if range.contains(&target) || Some(target) != exit { u64::from(target) } else { u64::from(range.end) }
        };
        let code = flow.code;
        let mut leaders = BTreeSet::from([range.start]);
        for group in &outer {
            leaders.insert(group.span.start);
            leaders.insert(group.span.end);
        }
        for (index, instruction) in code.iter().enumerate() {
            if !range.contains(&instruction.offset) || group_at(instruction.offset).is_some() {
                continue;
            }
            match &instruction.operand {
                Operand::Target(target) => {
                    leaders.insert(*target);
                }
                Operand::Targets(list) => leaders.extend(list.iter().copied()),
                _ => {}
            }
            if ends_block(instruction)
                && let Some(next) = code.get(index + 1)
            {
                leaders.insert(next.offset);
            }
        }
        self.entry.insert(range.start, entry);
        let mut blocks: Vec<Block> = Vec::new();
        let mut open: Option<u32> = None;
        for (index, instruction) in code.iter().enumerate() {
            let offset = instruction.offset;
            if !range.contains(&offset) {
                continue;
            }
            if let Some(group) = group_at(offset) {
                if offset == group.span.start {
                    if let Some(start) = open.take() {
                        self.hand_over(flow, offset, true);
                        self.close(&mut blocks, start, Term::Fall);
                    }
                    let stmts = self.group(flow, group);
                    let term = group.exit.map_or(Term::Return(String::new()), |target| Term::Jump(map(target)));
                    blocks.push(Block { start: u64::from(offset), stmts, term });
                }
                continue;
            }
            if leaders.contains(&offset)
                && let Some(start) = open.take()
            {
                self.hand_over(flow, offset, true);
                self.close(&mut blocks, start, Term::Fall);
            }
            if open.is_none() {
                open = Some(offset);
                self.stack = self.entry.get(&offset).cloned().unwrap_or_default();
                self.out.clear();
            }
            if let Some(term) = self.terminator(flow, index, &map, range.end) {
                if let Some(start) = open.take() {
                    self.close(&mut blocks, start, term);
                }
            } else {
                self.step(0, instruction);
            }
        }
        if let Some(start) = open.take() {
            self.hand_over(flow, range.end, true);
            self.close(&mut blocks, start, Term::Fall);
        }
        blocks.push(Block { start: u64::from(range.end), stmts: Vec::new(), term: Term::Return(String::new()) });
        crate::cfg::structure(blocks)
    }

    fn close(&mut self, blocks: &mut Vec<Block>, start: u32, term: Term) {
        blocks.push(Block { start: u64::from(start), stmts: std::mem::take(&mut self.out), term });
        self.stack.clear();
    }

    /// A try statement: the try block and its handlers, each structured on its own.
    fn group(&mut self, flow: &Flow<'_>, group: &Group<'_>) -> Vec<String> {
        let mut lines = vec!["try {".to_owned()];
        lines.extend(self.region(flow, group.try_range.clone(), Vec::new(), group.exit));
        let ex = || vec!["ex".to_owned()];
        for clause in &group.clauses {
            let (head, entry) = match clause.handler {
                Handler::Catch(token) => (format!("}} catch ({} ex) {{", self.assembly.type_name(token)), ex()),
                Handler::Filter(start) => {
                    lines.push("} filter (object ex) {".to_owned());
                    lines.extend(self.region(flow, start..clause.handler_range.start, ex(), None));
                    lines.push("} catch (object ex) {".to_owned());
                    lines.push("  // when the filter above returns true".to_owned());
                    lines.extend(self.region(flow, clause.handler_range.clone(), ex(), group.exit));
                    continue;
                }
                Handler::Finally => ("} finally {".to_owned(), Vec::new()),
                Handler::Fault => ("} fault {".to_owned(), Vec::new()),
            };
            lines.push(head);
            lines.extend(self.region(flow, clause.handler_range.clone(), entry, group.exit));
        }
        lines.push("}".to_owned());
        lines
    }

    /// Hand the values on the stack to the block at `target`: as they are when this block is
    /// the only one falling into it, else in the temporaries every edge into it assigns.
    fn hand_over(&mut self, flow: &Flow<'_>, target: u32, fall: bool) {
        if self.stack.is_empty() {
            return;
        }
        let values = std::mem::take(&mut self.stack);
        if fall && flow.preds.get(&target) == Some(&1) && !self.entry.contains_key(&target) {
            self.entry.insert(target, values);
            return;
        }
        let seen = self.seen.entry(target).or_default();
        seen.resize_with(seen.len().max(values.len()), BTreeSet::new);
        for (slot, value) in values.iter().enumerate() {
            seen[slot].insert(value.clone());
        }
        let slots = if let Some(slots) = self.entry.get(&target) {
            slots.clone()
        } else {
            let same = self.same.get(&target).cloned().unwrap_or_default();
            let slots: Vec<String> = (0..values.len())
                .map(|slot| same.get(slot).cloned().flatten().unwrap_or_else(|| self.temp()))
                .collect();
            self.entry.insert(target, slots.clone());
            slots
        };
        let same = self.same.get(&target).cloned().unwrap_or_default();
        let mut stack = Vec::with_capacity(values.len());
        for (slot, (name, value)) in slots.iter().zip(values).enumerate() {
            if name != &value && same.get(slot).is_none_or(Option::is_none) {
                self.out.push(format!("{name} = {value};"));
            }
            // What stays on this side of the edge: a plain value as it is, else its temporary.
            stack.push(if is_simple(&value) { value } else { name.clone() });
        }
        self.stack = stack;
    }

    /// The end of a block that the instruction at `index` makes, if it ends one.
    fn terminator(&mut self, flow: &Flow<'_>, index: usize, map: &dyn Fn(u32) -> u64, end: u32) -> Option<Term> {
        let code = flow.code;
        let instruction = &code[index];
        let name = instruction.name;
        let next = code.get(index + 1).map(|next| next.offset);
        let term = match (&instruction.operand, name) {
            (_, "ret") => {
                let text = match self.return_type() {
                    Some(ty) if ty != "void" => {
                        let value = self.pop();
                        format!("return {};", self.typed(&ty, value))
                    }
                    _ => "return;".to_owned(),
                };
                Term::Return(text)
            }
            (_, "throw") => Term::Return(format!("throw {};", self.pop())),
            (_, YIELD_BREAK) => Term::Return("yield break;".to_owned()),
            (_, "rethrow") => Term::Return("throw;".to_owned()),
            (_, "endfilter") => Term::Return(format!("return {}; // the filter's answer", self.pop())),
            (_, "endfinally") => Term::Jump(u64::from(end)),
            (Operand::Target(target), "leave" | "leave.s") => Term::Jump(map(*target)),
            (Operand::Target(target), "br" | "br.s") => {
                self.hand_over(flow, *target, false);
                Term::Jump(map(*target))
            }
            (Operand::Target(target), _) if name.starts_with('b') => {
                let (cond, neg) = if name.starts_with("brtrue") || name.starts_with("brfalse") {
                    let value = self.pop();
                    let want = name.starts_with("brtrue");
                    (self.truth(&value, want), self.truth(&value, !want))
                } else {
                    let [left, right]: [String; 2] = self.pop_n(2).try_into().unwrap_or_default();
                    let (op, opposite) = comparison(name);
                    (format!("{left} {op} {right}"), format!("{left} {opposite} {right}"))
                };
                self.hand_over(flow, *target, false);
                if let Some(next) = next {
                    self.hand_over(flow, next, true);
                }
                Term::Cond { cond, neg, target: map(*target) }
            }
            (Operand::Targets(targets), "switch") => {
                let value = self.pop();
                // The default case: what follows, or where a `br` right after the switch goes.
                let default = match code.get(index + 1) {
                    Some(Instruction { operand: Operand::Target(target), name: "br" | "br.s", .. }) => Some(*target),
                    other => other.map(|next| next.offset),
                };
                let mut arms: Vec<u64> = Vec::new();
                for target in targets.iter().chain(&default) {
                    let saved = self.stack.clone();
                    self.hand_over(flow, *target, false);
                    self.stack = saved;
                    arms.push(map(*target));
                }
                if let Some(next) = next {
                    self.hand_over(flow, next, true);
                }
                let cases = u64::try_from(targets.len()).unwrap_or(u64::MAX);
                Term::Switch { idx: value, base: if default.is_some() { cases } else { u64::MAX }, arms }
            }
            _ => return None,
        };
        if matches!(term, Term::Return(_)) || matches!(name, "leave" | "leave.s" | "endfinally") {
            self.stack.clear();
        }
        Some(term)
    }
}
