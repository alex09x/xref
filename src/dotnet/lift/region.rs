/*
 * xref — Ultra blazing fast cross-references of an x86-64 ELF binary
 * Copyright (c) 2026 Alexander Panasenko
 *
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
//! they are. Starting with v0.14.6 a `leave` to any other place is a jump out of the statement,
//! and its target starts a block of the code around it.

use std::collections::BTreeSet;
use std::ops::Range;

use super::super::il::{Clause, Handler, Instruction};
use super::Lifter;
use super::flow::{Flow, Group, ends_block, targets};
use super::keys::{self, Frame};
use super::order::Value;
use crate::cfg::{Block, Term};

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
                let same = slots.into_iter().map(super::joins::unchanged).collect();
                (target, same)
            })
            .collect();
        self.temps = 0;
        self.temp_types.clear();
        self.opposites = crate::opposite::Opposites::default();
        self.shared.clear();
        self.entry.clear();
        self.out.clear();
        self.stack.clear();
        self.region(&flow, range, Vec::new(), None)
    }

    /// The code in `range` structured, entered with `entry` on the stack; a jump to `exit` leaves
    /// through the end of the range.
    fn region(&mut self, flow: &Flow<'_>, range: Range<u32>, entry: Vec<Value>, exit: Option<u32>) -> Vec<String> {
        let outer = flow.outer(&range);
        let group_at = |offset: u32| outer.iter().copied().find(|group| group.span.contains(&offset));
        let runs =
            |&(index, instruction): &(usize, &Instruction)| flow.live[index] && range.contains(&instruction.offset);
        let mut leaders = BTreeSet::from([range.start]);
        for (index, instruction) in flow.code.iter().enumerate().filter(runs) {
            // A `leave` in a try block starts a block of the code around it too (#454).
            leaders.extend(targets(instruction));
            if ends_block(instruction)
                && let Some(next) = flow.code.get(index + 1)
            {
                leaders.insert(next.offset);
            }
        }
        self.entry.insert(range.start, entry);
        self.frames.push(Frame { range: range.clone(), exit });
        let mut blocks: Vec<Block> = Vec::new();
        let mut open: Option<u32> = None;
        for (index, instruction) in flow.code.iter().enumerate().filter(runs) {
            let offset = instruction.offset;
            let group = group_at(offset);
            if (group.is_some_and(|group| offset == group.span.start) || leaders.contains(&offset))
                && let Some(start) = open.take()
            {
                self.hand_over(flow, offset, true);
                self.close(&mut blocks, start, Term::Fall);
            }
            if let Some(group) = group {
                if offset == group.span.start {
                    let stmts = self.group(flow, group);
                    let term = group
                        .exit
                        .map_or(Term::Return(String::new()), |target| Term::Jump(keys::target(&self.frames, target)));
                    blocks.push(Block { start: keys::block(&self.frames, offset), stmts, term });
                }
                continue;
            }
            if open.is_none() {
                open = Some(offset);
                self.stack = self.entered_with(offset);
                self.out.clear();
            }
            if let Some(term) = self.terminator(flow, index) {
                if let Some(start) = open.take() {
                    self.close(&mut blocks, start, term);
                }
            } else {
                self.next = flow.code.get(index + 1).map_or("", |next| next.name);
                self.step(0, instruction);
            }
        }
        if let Some(start) = open.take() {
            self.hand_over(flow, range.end, true);
            self.close(&mut blocks, start, Term::Fall);
        }
        // Where the code after the range goes on: a jump there is no return (#446).
        blocks.push(Block { start: keys::end_of(&self.frames), stmts: Vec::new(), term: Term::Fall });
        self.frames.pop();
        let leave = self.leaving(flow, range.start, exit);
        self.opposites.learn(&blocks);
        crate::cfg::structure_part(blocks, leave.as_deref())
    }

    fn close(&mut self, blocks: &mut Vec<Block>, start: u32, term: Term) {
        blocks.push(Block { start: keys::block(&self.frames, start), stmts: std::mem::take(&mut self.out), term });
        self.stack.clear();
    }

    /// A try statement: the try block and its handlers, each structured on its own.
    fn group(&mut self, flow: &Flow<'_>, group: &Group<'_>) -> Vec<String> {
        let mut lines = vec!["try {".to_owned()];
        lines.extend(self.region(flow, group.try_range.clone(), Vec::new(), group.exit));
        let ex = || vec![Value::from("ex".to_owned())];
        for clause in &group.clauses {
            let (head, entry, exit) = match clause.handler {
                Handler::Catch(token) => {
                    (format!("}} catch ({} ex) {{", self.assembly.type_name(token)), ex(), group.exit)
                }
                Handler::Filter(start) => {
                    lines.push("} filter (object ex) {".to_owned());
                    lines.extend(self.region(flow, start..clause.handler_range.start, ex(), None));
                    lines.push("} catch (object ex) {".to_owned());
                    lines.push("  // when the filter above returns true".to_owned());
                    lines.extend(self.region(flow, clause.handler_range.clone(), ex(), group.exit));
                    continue;
                }
                Handler::Finally => ("} finally {".to_owned(), Vec::new(), None),
                Handler::Fault => ("} fault {".to_owned(), Vec::new(), None),
            };
            lines.push(head);
            lines.extend(self.region(flow, clause.handler_range.clone(), entry, exit));
        }
        lines.push("}".to_owned());
        lines
    }
}
