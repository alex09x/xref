/*
 * xref — Ultra blazing fast cross-references of an x86-64 ELF binary
 * Copyright (c) 2026 Alexander Panasenko
 *
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Control-flow structuring: T1/T2 region reduction of basic blocks into structured `if`,
//! `if`/`else`, `while`, `do`/`while` and `switch` statements with dead-label elimination.

use std::collections::{BTreeMap, BTreeSet};

use crate::opposite::Opposites;
use crate::reduce::{coalesce_switches, effective_jump, is_stub, prune_unreachable, step_loops_and_jumps, trim_parens};

#[derive(Clone, PartialEq, Eq)]
pub enum Term {
    Fall,
    Jump(u64),
    Cond { cond: String, neg: String, target: u64 },
    Switch { idx: String, base: u64, arms: Vec<u64> },
    Return(String),
}

pub struct Block {
    pub start: u64,
    pub stmts: Vec<String>,
    pub term: Term,
}

impl Block {
    /// All lines of the block, with the texts of its end.
    pub fn texts(&mut self) -> impl Iterator<Item = &mut String> {
        let ends: Vec<&mut String> = match &mut self.term {
            Term::Cond { cond, neg, .. } => vec![cond, neg],
            Term::Switch { idx, .. } => vec![idx],
            Term::Return(text) => vec![text],
            _ => Vec::new(),
        };
        self.stmts.iter_mut().chain(ends)
    }
}

pub fn indent(lines: &[String]) -> Vec<String> {
    lines.iter().map(|line| format!("  {line}")).collect()
}

pub fn wrap_if(cond: &str, then_body: &[String], else_body: Option<&[String]>) -> Vec<String> {
    let mut out = vec![format!("if ({}) {{", trim_parens(cond))];
    out.extend(indent(then_body));
    if let Some(els) = else_body {
        out.push("} else {".to_owned());
        out.extend(indent(els));
    }
    out.push("}".to_owned());
    out
}

fn preds(blocks: &[Block]) -> Vec<usize> {
    let mut counts = vec![0; blocks.len()];
    let mut add = |target: u64| {
        if let Ok(idx) = blocks.binary_search_by_key(&target, |b| b.start) {
            counts[idx] += 1;
        }
    };
    let mut stmt_targets = BTreeSet::new();
    for block in blocks {
        stmt_targets.extend(crate::loops::stmt_gotos(&block.stmts));
        match &block.term {
            Term::Jump(t) | Term::Cond { target: t, .. } => add(*t),
            Term::Switch { arms, .. } => {
                let unique: BTreeSet<u64> = arms.iter().copied().collect();
                for arm in unique {
                    add(arm);
                }
            }
            Term::Fall | Term::Return(_) => {}
        }
    }
    for addr in stmt_targets {
        add(addr);
    }
    counts
}

pub const fn can_fall(blocks: &[Block], idx: usize) -> bool {
    idx > 0 && matches!(blocks[idx - 1].term, Term::Fall | Term::Cond { .. })
}

fn lower_switch(blocks: &mut Vec<Block>, i: usize, p: &[usize]) {
    let Term::Switch { idx, base, arms } = blocks[i].term.clone() else { return };
    let mut groups: Vec<(u64, Vec<usize>)> = Vec::new();
    for (case_idx, &arm) in arms.iter().enumerate().filter(|&(_, &arm)| arm != crate::tables::NOWHERE) {
        if let Some((_, list)) = groups.iter_mut().find(|(a, _)| *a == arm) {
            list.push(case_idx);
        } else {
            groups.push((arm, vec![case_idx]));
        }
    }
    let arm_cand = |arm: u64| {
        // The first block also runs without the switch, so it cannot move into an arm.
        let alone = |&t: &usize| t > 0 && t != i && !can_fall(blocks, t) && p[t] == 1;
        blocks.binary_search_by_key(&arm, |b| b.start).ok().filter(alone)
    };
    let inlined: BTreeSet<u64> = groups
        .iter()
        .filter_map(|&(arm, _)| {
            let t = arm_cand(arm)?;
            (matches!(blocks[t].term, Term::Return(_)) || effective_jump(blocks, t).is_some()).then_some(arm)
        })
        .collect();
    let next_start = blocks[i + 1..].iter().find(|b| !inlined.contains(&b.start)).map(|b| b.start);
    let mut join_counts: BTreeMap<u64, usize> = BTreeMap::new();
    for &(arm, ref cases) in &groups {
        if let Some(jmp) = arm_cand(arm).and_then(|t| effective_jump(blocks, t)) {
            *join_counts.entry(jmp).or_insert(0) += cases.len();
        }
    }
    let break_target = join_counts
        .into_iter()
        .max_by_key(|&(jmp, cnt)| (cnt, Some(jmp) == next_start))
        .map(|(jmp, _)| jmp)
        .or(next_start);
    let mut lines = vec![format!("switch ({}) {{ // table {base:#x}", trim_parens(&idx))];
    let mut removed = Vec::new();
    let mut has_break = false;
    for (arm, cases) in groups {
        let header: String = cases.iter().map(|c| format!("case {c} ({c:#x}):")).collect::<Vec<_>>().join(" ");
        let cand = arm_cand(arm);
        if let Some(t) = cand
            && let Term::Return(ref ret) = blocks[t].term
        {
            lines.push(format!("  {header}"));
            lines.extend(indent(&indent(&blocks[t].stmts)));
            if !ret.is_empty() {
                lines.push(format!("    {ret}"));
            }
            removed.push(arm);
            continue;
        }
        if let Some(t) = cand
            && let Some(jmp) = effective_jump(blocks, t)
        {
            lines.push(format!("  {header}"));
            lines.extend(indent(&indent(&blocks[t].stmts)));
            if Some(jmp) == break_target {
                lines.push("    break;".to_owned());
                has_break = true;
            } else {
                lines.push(format!("    goto L_{jmp:x};"));
            }
            removed.push(arm);
            continue;
        }
        // A case that goes straight to where the switch goes on does nothing (#519).
        if Some(arm) == break_target {
            lines.push(format!("  {header} break;"));
            has_break = true;
            continue;
        }
        lines.push(format!("  {header} goto L_{arm:x};"));
    }
    lines.push("}".to_owned());
    blocks[i].stmts.extend(lines);
    blocks[i].term =
        if has_break && let Some(bt) = break_target { Term::Jump(bt) } else { Term::Return(String::new()) };
    blocks.retain(|b| !removed.contains(&b.start));
}

fn step_diamonds(blocks: &mut Vec<Block>, p: &[usize]) -> bool {
    for i in 0..blocks.len() {
        let Term::Cond { ref cond, ref neg, target } = blocks[i].term else { continue };
        let excl = |t: usize, join: u64| {
            t > 0 && p[t] == 1 && ((t == i + 2 && blocks[i + 1].term == Term::Jump(join)) || !can_fall(blocks, t))
        };
        if i + 1 < blocks.len()
            && p[i + 1] == 0
            && let Some(join) = effective_jump(blocks, i + 1)
            && join != blocks[i].start
            && join != target
            && let Ok(t) = blocks.binary_search_by_key(&target, |b| b.start)
            && t != i
            && t != i + 1
            && effective_jump(blocks, t) == Some(join)
            && (excl(t, join) || (join > blocks[i].start && is_stub(&blocks[t], false)))
        {
            let neg = neg.clone();
            let (then_s, els_s, idx) = if excl(t, join) {
                let (b_hi, b_lo) = (blocks.remove(t.max(i + 1)), blocks.remove(t.min(i + 1)));
                let (then, els) = if t > i + 1 { (b_lo, b_hi) } else { (b_hi, b_lo) };
                (then.stmts, els.stmts, i - usize::from(t < i))
            } else {
                let els_stmts = blocks[t].stmts.clone();
                (blocks.remove(i + 1).stmts, els_stmts, i)
            };
            blocks[idx].stmts.extend(wrap_if(&neg, &then_s, Some(&els_s)));
            blocks[idx].term = Term::Jump(join);
            return true;
        }
        if i + 1 < blocks.len()
            && p[i + 1] > 0
            && is_stub(&blocks[i + 1], false)
            && let Some(join) = effective_jump(blocks, i + 1)
            && join > blocks[i].start
            && join != target
            && let Ok(t) = blocks.binary_search_by_key(&target, |b| b.start)
            && t != i
            && t != i + 1
            && effective_jump(blocks, t) == Some(join)
            && ((t > 0 && !can_fall(blocks, t) && p[t] == 1) || is_stub(&blocks[t], false))
        {
            let (cond, fall_stmts) = (cond.clone(), blocks[i + 1].stmts.clone());
            let (target_stmts, idx) = if t > 0 && !can_fall(blocks, t) && p[t] == 1 {
                (blocks.remove(t).stmts, i - usize::from(t < i))
            } else {
                (blocks[t].stmts.clone(), i)
            };
            blocks[idx].stmts.extend(wrap_if(&cond, &target_stmts, Some(&fall_stmts)));
            blocks[idx].term = Term::Jump(join);
            return true;
        }
    }
    false
}

fn step_ifs(blocks: &mut Vec<Block>, p: &[usize]) -> bool {
    for i in 0..blocks.len() {
        let Term::Cond { ref cond, ref neg, target } = blocks[i].term else { continue };
        if i + 1 < blocks.len() && p[i + 1] == 0 && effective_jump(blocks, i + 1) == Some(target) {
            let neg = neg.clone();
            let then = blocks.remove(i + 1);
            blocks[i].stmts.extend(wrap_if(&neg, &then.stmts, None));
            blocks[i].term = Term::Jump(target);
            return true;
        }
        if i + 2 < blocks.len()
            && blocks[i + 2].start == target
            && p[i + 1] == 0
            && matches!(blocks[i + 1].term, Term::Return(_))
        {
            let neg = neg.clone();
            let mut then = blocks.remove(i + 1);
            if let Term::Return(ret) = then.term
                && !ret.is_empty()
            {
                then.stmts.push(ret);
            }
            blocks[i].stmts.extend(wrap_if(&neg, &then.stmts, None));
            blocks[i].term = Term::Fall;
            return true;
        }
        let Some(t) = blocks.binary_search_by_key(&target, |b| b.start).ok().filter(|&t| t != i) else { continue };
        let scan_end = blocks.len().min(i + 96);
        let post_loop_cont = matches!(&blocks[t].term, Term::Return(r) if r.is_empty() || r.starts_with("return"))
            && blocks[i + 1..scan_end].iter().any(|b| match b.term {
                Term::Jump(back) | Term::Cond { target: back, .. } => {
                    back <= blocks[i].start && blocks[t].start > b.start
                }
                _ => false,
            });
        if !post_loop_cont
            && t > 0
            && !can_fall(blocks, t)
            && p[t] == 1
            && (matches!(&blocks[t].term, Term::Return(r) if !r.is_empty())
                || (i + 1 < blocks.len() && effective_jump(blocks, t) == Some(blocks[i + 1].start)))
        {
            let cond = cond.clone();
            let mut blk = blocks.remove(t);
            if let Term::Return(ret) = blk.term {
                blk.stmts.push(ret);
            }
            let idx = usize::from(t < i);
            blocks[i - idx].stmts.extend(wrap_if(&cond, &blk.stmts, None));
            blocks[i - idx].term = Term::Fall;
            return true;
        }
        if !post_loop_cont
            && let Term::Return(ref ret) = blocks[t].term
            && !ret.is_empty()
            && is_stub(&blocks[t], true)
        {
            let cond = cond.clone();
            let mut stmts = blocks[t].stmts.clone();
            stmts.push(ret.clone());
            blocks[i].stmts.extend(wrap_if(&cond, &stmts, None));
            blocks[i].term = Term::Fall;
            return true;
        }
    }
    false
}

fn step_structured(blocks: &mut Vec<Block>) -> bool {
    prune_unreachable(blocks) || {
        let p = preds(blocks);
        step_loops_and_jumps(blocks, &p) || step_diamonds(blocks, &p) || step_ifs(blocks, &p)
    }
}

fn step_fallback(blocks: &mut Vec<Block>) -> bool {
    if crate::loop_region::step_region_loop(blocks) {
        return true;
    }
    let p = preds(blocks);
    if crate::loops::step_cond_fallback(blocks, &p) {
        return true;
    }
    if let Some(i) = blocks.iter().position(|b| matches!(b.term, Term::Switch { .. })) {
        lower_switch(blocks, i, &p);
        return true;
    }
    false
}

pub fn structure(blocks: Vec<Block>) -> Vec<String> {
    structure_with_gotos(blocks, false)
}

/// The blocks of a part of the code, as a try block. The last block is where the code behind the
/// part starts, and `leave` the statement that goes there from any place, if there is one: it is
/// used when the way there would need a flag.
pub fn structure_part(blocks: Vec<Block>, leave: Option<&str>) -> Vec<String> {
    let end = blocks.last().map_or(0, |block| block.start);
    let opposites = Opposites::of_blocks(&blocks);
    let mut lines = structure_with_gotos(blocks, true);
    let mut out = lines.clone();
    crate::goto_elim::eliminate_forward_gotos(&mut out, &opposites);
    let (jump, flag) = (format!("goto L_{end:x};"), format!("skip_{end:x}"));
    if let Some(leave) = leave
        && out.iter().any(|line| line.contains(&jump) || line.contains(&flag))
    {
        for line in &mut lines {
            if let Some(before) = line.strip_suffix(&jump) {
                *line = format!("{before}{leave}");
            }
        }
        crate::goto_elim::eliminate_forward_gotos(&mut lines, &opposites);
        return lines;
    }
    out
}

pub fn structure_with_gotos(mut blocks: Vec<Block>, keep_gotos: bool) -> Vec<String> {
    let opposites = if keep_gotos { Opposites::default() } else { Opposites::of_blocks(&blocks) };
    prune_unreachable(&mut blocks);
    coalesce_switches(&mut blocks);
    while step_structured(&mut blocks)
        || step_fallback(&mut blocks)
        || crate::return_stubs::inline_stmt_return_gotos(&mut blocks)
    {}
    for block in &mut blocks {
        match &block.term {
            Term::Return(ret) if !ret.is_empty() => block.stmts.push(ret.clone()),
            Term::Jump(t) => block.stmts.push(format!("goto L_{t:x};")),
            Term::Cond { cond, target, .. } => {
                block.stmts.push(format!("if ({}) goto L_{target:x};", trim_parens(cond)));
            }
            _ => {}
        }
    }
    let gotos: BTreeSet<u64> = blocks.iter().flat_map(|b| crate::loops::stmt_gotos(&b.stmts)).collect();
    let mut out = Vec::new();
    for block in blocks {
        if gotos.contains(&block.start) {
            out.push(format!("L_{:x}:", block.start));
        }
        out.extend(indent(&block.stmts));
    }
    if !keep_gotos {
        crate::goto_elim::eliminate_forward_gotos(&mut out, &opposites);
    }
    crate::do_names::hoist(&mut out);
    out
}

#[cfg(test)]
#[path = "cfg_tests.rs"]
mod tests;
