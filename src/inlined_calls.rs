/*
 * xref — Ultra blazing fast cross-references of an x86-64 ELF binary
 * Copyright (c) 2026 Alexander Panasenko
 *
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A call whose result is read once prints inside the expression that reads it. When that expression
//! is dropped, because nothing reads its value, the call still ran: it prints as a statement (#471).

use std::collections::HashSet;

use iced_x86::{ConditionCode, FlowControl, Instruction};

use crate::bit_ops::STATUS;
use crate::cfg::{Block, Term};
use crate::expr::{Flags, State};
use crate::ssa_cfg::gpr_idx;
use crate::ssa_webs::SsaCfg;

/// A call that waits for the expression that reads its result.
pub struct Pending {
    call: String,
    /// The call without its arguments, `store(`: the text of the arguments may still change.
    head: usize,
    /// How many statements the block had when the call was made.
    from: usize,
}

impl Pending {
    pub fn new(call: &str, from: usize) -> Self {
        let mut depth = 0;
        let open = call.char_indices().rev().find(|&(_, c)| {
            depth += i32::from(c == ')') - i32::from(c == '(');
            depth == 0
        });
        Self { call: call.to_owned(), head: open.map_or(call.len(), |(at, _)| at + 1), from }
    }

    /// How often `text` has a call of the same function, or with `exact` this very call.
    fn count_in(&self, text: &str, exact: bool) -> usize {
        let wanted = if exact { self.call.as_str() } else { &self.call[..self.head] };
        let word = |c: char| c.is_ascii_alphanumeric() || "_.$:".contains(c);
        text.match_indices(wanted).filter(|(at, _)| !text[..*at].ends_with(word)).count()
    }

    fn is_in(&self, text: &str) -> bool {
        self.count_in(text, false) > 0
    }
}

fn in_flags(flags: &Flags, has: &dyn Fn(&str) -> bool) -> bool {
    let pair = flags.ovf.iter().flat_map(|(a, b)| [a, b]);
    pair.chain([&flags.lhs, &flags.rhs]).chain(&flags.carry).any(|text| has(text))
}

/// Whether a later instruction can still print a text that `has` the call.
fn is_held(state: &State, has: &dyn Fn(&str) -> bool) -> bool {
    let others = state.stack.values().chain(state.outgoing.values()).chain(&state.x87).chain(&state.pushed);
    state.inline_regs.values().chain(others).chain(&state.switch_idx).any(|text| has(text))
        || state.flags.as_ref().is_some_and(|flags| in_flags(flags, has))
        || state.regs.iter().any(|(reg, text)| gpr_idx(*reg).is_none() && has(text))
}

/// How often the statements of `block` since `call` was made have it, or a call of the same function.
fn printed(block: &Block, call: &Pending, exact: bool) -> usize {
    let ends = match &block.term {
        Term::Cond { cond, .. } => call.count_in(cond, exact),
        Term::Switch { idx, .. } => call.count_in(idx, exact),
        Term::Return(text) => call.count_in(text, exact),
        Term::Fall | Term::Jump(_) => 0,
    };
    let from = call.from.min(block.stmts.len());
    let lines = block.stmts[from..].iter().filter(|line| !line.starts_with("/*"));
    ends + lines.map(|line| call.count_in(line, exact)).sum::<usize>()
}

/// How many instructions read the flags that `ins_idx` leaves, on all ways from it up to where they
/// are changed.
pub fn flag_reads(ssa: &SsaCfg, ins_idx: usize) -> usize {
    readers(ssa, ins_idx).0.len()
}

/// Which of the flags that `ins_idx` leaves an instruction reads later.
pub fn read_later(ssa: &SsaCfg, ins_idx: usize) -> u32 {
    readers(ssa, ins_idx).1
}

/// The conditions that are read from the flags that `ins_idx` leaves.
pub fn conditions(ssa: &SsaCfg, ins_idx: usize) -> HashSet<ConditionCode> {
    readers(ssa, ins_idx).0.into_iter().map(|at| ssa.insns[at].condition_code()).collect()
}

fn readers(ssa: &SsaCfg, ins_idx: usize) -> (HashSet<usize>, u32) {
    let (mut readers, mut read) = (HashSet::new(), 0);
    let mut seen = HashSet::new();
    // Where to go on, with the flags still there: `stc` changes only one of them.
    let mut open = vec![(ins_idx + 1, STATUS)];
    let ends = |ins: &Instruction| matches!(ins.flow_control(), FlowControl::Call | FlowControl::Return);
    while let Some((mut at, mut left)) = open.pop() {
        while let Some(ins) = ssa.insns.get(at).filter(|_| left != 0 && seen.insert((at, left))) {
            if ins.rflags_read() & left != 0 {
                readers.insert(at);
                read |= ins.rflags_read() & left;
            }
            left &= !ins.rflags_modified();
            if ends(ins) {
                break;
            }
            let target = crate::scan::branch_target(ins);
            let target = target.and_then(|start| ssa.insns.binary_search_by_key(&start, Instruction::ip).ok());
            open.extend(target.map(|at| (at, left)));
            if matches!(ins.flow_control(), FlowControl::UnconditionalBranch | FlowControl::IndirectBranch) {
                break;
            }
            at += 1;
        }
    }
    (readers, read)
}

/// Prints the call `at` of those that wait where it was made, as the statement `line` makes of it, and
/// takes it off the list.
fn print_where_made(state: &mut State, block: &mut Block, at: usize, line: impl FnOnce(&str) -> String) -> Pending {
    let call = state.pending_calls.remove(at);
    block.stmts.insert(call.from.min(block.stmts.len()), line(&call.call));
    for later in &mut state.pending_calls[at..] {
        later.from += 1;
    }
    call
}

fn flag_texts(flags: &mut Flags) -> impl Iterator<Item = &mut String> {
    let pair = flags.ovf.iter_mut().flat_map(|(a, b)| [a, b]);
    pair.chain([&mut flags.lhs, &mut flags.rhs]).chain(&mut flags.carry)
}

/// Gives a name to each waiting call that `lines` have: they run under the condition `cond` of the
/// instruction at `ip`, and the call ran before it.
pub fn name_in(state: &mut State, block: &mut Block, ip: u64, cond: &mut String, lines: &mut [String]) {
    for at in (0..state.pending_calls.len()).rev() {
        if !lines.iter().any(|line| state.pending_calls[at].count_in(line, true) > 0) {
            continue;
        }
        let name = if at == 0 { format!("ret_{ip:x}") } else { format!("ret_{ip:x}_{at}") };
        let call = print_where_made(state, block, at, |call| format!("unk64 {name} = {call};"));
        let after = (call.from + 1).min(block.stmts.len());
        let texts = lines.iter_mut().chain([&mut *cond]).chain(&mut block.stmts[after..]);
        let texts = texts.chain(state.regs.values_mut()).chain(state.inline_regs.values_mut());
        let texts = texts.chain(state.outgoing.values_mut()).chain(state.stack.values_mut()).chain(&mut state.pushed);
        for text in texts.chain(state.flags.iter_mut().flat_map(flag_texts)) {
            *text = text.replace(&call.call, &name);
        }
    }
}

/// The calls in the flags that this instruction left. Several conditions on one result would print
/// the call several times: it gets a name first. With no condition the flags are dropped.
fn settle_flags(ssa: &SsaCfg, ins_idx: usize, state: &mut State, block: &mut Block) {
    let Some(mut flags) = state.flags.take() else { return };
    let held: Vec<usize> = (0..state.pending_calls.len())
        .filter(|&at| in_flags(&flags, &|text| state.pending_calls[at].is_in(text)))
        .collect();
    let reads = if held.is_empty() { 1 } else { flag_reads(ssa, ins_idx) };
    if reads == 0 {
        return;
    }
    if reads > 1 {
        for &at in held.iter().rev() {
            let name = format!("ret_{:x}", ssa.insns[ins_idx].ip());
            let name = if held.len() > 1 { format!("{name}_{at}") } else { name };
            let call = print_where_made(state, block, at, |call| format!("unk64 {name} = {call};"));
            for text in flag_texts(&mut flags) {
                *text = text.replace(&call.call, &name);
            }
        }
    }
    state.flags = Some(flags);
}

/// Prints the calls whose text nothing holds any more after the instruction `ins_idx` and no
/// statement has.
pub fn keep(ssa: &SsaCfg, ins_idx: usize, state: &mut State, block: &mut Block) {
    if state.pending_calls.is_empty() {
        return;
    }
    settle_flags(ssa, ins_idx, state, block);
    let (done, open): (Vec<Pending>, Vec<Pending>) =
        std::mem::take(&mut state.pending_calls).into_iter().partition(|call| printed(block, call, true) > 0);
    state.pending_calls = open;
    let mut at = 0;
    while let Some(call) = state.pending_calls.get(at) {
        // The arguments may have another text by now: then a call of the same function counts, but not
        // one that belongs to another call.
        let others = done.iter().filter(|other| other.call[..other.head] == call.call[..call.head]).count();
        if is_held(state, &|text| call.count_in(text, true) > 0) {
            at += 1;
        } else if printed(block, call, false) > others {
            state.pending_calls.remove(at);
        } else if is_held(state, &|text| call.is_in(text)) {
            at += 1;
        } else {
            print_where_made(state, block, at, |call| format!("{call};"));
        }
    }
}
