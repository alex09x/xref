/*
 * xref — Ultra blazing fast cross-references of an x86-64 ELF binary
 * Copyright (c) 2026 Alexander Panasenko
 *
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Multi-block natural loop region detection and structuring (`while` and `do`/`while` with
//! scope-aware `break;` and `continue;` rewriting).

use std::collections::{BTreeMap, BTreeSet};

use crate::cfg::{Block, Term};
use crate::loop_shape::{tested_at_end, tested_at_head};
use crate::loops::{block_targets, has_open_goto};
use crate::reduce::{rewrite_breaks, trim_parens};

fn is_valid_loop_region(blocks: &[Block], targets: &[Vec<u64>], h: usize, l: usize) -> bool {
    if blocks[h..=l].iter().any(|b| matches!(b.term, Term::Switch { .. })) {
        return false;
    }
    let Some(lo) = blocks[h + 1..=l].first().map(|b| b.start) else { return true };
    let hi = blocks[l].start;
    let interior: BTreeSet<u64> = blocks[h + 1..=l].iter().map(|b| b.start).collect();
    for (idx, bt) in targets.iter().enumerate() {
        if !(h..=l).contains(&idx) && bt.iter().any(|&t| t >= lo && t <= hi && interior.contains(&t)) {
            return false;
        }
    }
    for m in h..=l {
        let m_hi = blocks[m].start;
        if targets[m].iter().any(|&t| t >= lo && t <= m_hi && interior.contains(&t)) {
            return false;
        }
    }
    true
}

/// How often the blocks `h..=l` jump to each block outside them. A label inside the text of a block
/// is no place where a loop can end.
pub fn exit_counts(blocks: &[Block], targets: &[Vec<u64>], h: usize, l: usize) -> BTreeMap<u64, usize> {
    let mut counts: BTreeMap<u64, usize> = BTreeMap::new();
    for &target in targets[h..=l].iter().flatten() {
        if blocks.binary_search_by_key(&target, |b| b.start).is_ok_and(|at| !(h..=l).contains(&at)) {
            *counts.entry(target).or_default() += 1;
        }
    }
    counts
}

/// Whether control goes on behind the loop from `head` at the end of its last block.
const fn falls_out(last: &Block, head: u64) -> bool {
    !closes(last, head) && matches!(last.term, Term::Fall | Term::Cond { .. })
}

fn choose_exit(blocks: &[Block], targets: &[Vec<u64>], h: usize, l: usize) -> Option<u64> {
    let region: BTreeSet<u64> = blocks[h..=l].iter().map(|b| b.start).collect();
    if blocks[h].stmts.is_empty()
        && let Term::Cond { target, .. } = blocks[h].term
        && l > h
        && !region.contains(&target)
        && !targets[h + 1..=l].iter().any(|bt| bt.contains(&blocks[h + 1].start))
    {
        return Some(target);
    }
    let mut counts = exit_counts(blocks, targets, h, l);
    let next_start = blocks.get(l + 1).map(|b| b.start);
    if let Some(nx) = next_start.filter(|_| falls_out(&blocks[l], blocks[h].start)) {
        *counts.entry(nx).or_default() += 1;
    }
    if let Some(nx) = next_start
        && counts.contains_key(&nx)
    {
        return Some(nx);
    }
    counts.into_iter().max_by_key(|&(_, c)| c).map(|(addr, _)| addr)
}

/// Whether the end of `block` jumps to `head`.
const fn closes(block: &Block, head: u64) -> bool {
    matches!(block.term, Term::Jump(t) | Term::Cond { target: t, .. } if t == head)
}

/// The smallest loop whose last block ends with a jump to its head.
fn find_best_natural(blocks: &[Block], targets: &[Vec<u64>]) -> Option<(usize, usize)> {
    smallest(blocks, targets, |h, l| l > h && closes(&blocks[l], blocks[h].start))
}

/// The smallest loop with a jump to its head only inside the text of its last block, as in a
/// `try` that a handler starts again. A jump from a loop inside that block stays a `goto`.
fn find_best_inner_jump(blocks: &[Block], targets: &[Vec<u64>]) -> Option<(usize, usize)> {
    smallest(blocks, targets, |h, l| {
        let falls = matches!(blocks[l].term, Term::Fall | Term::Cond { .. });
        has_open_goto(&blocks[l].stmts, blocks[h].start) && !(falls && l + 1 == blocks.len())
    })
}

fn smallest(blocks: &[Block], targets: &[Vec<u64>], ends: impl Fn(usize, usize) -> bool) -> Option<(usize, usize)> {
    let mut best: Option<(usize, usize)> = None;
    for h in 0..blocks.len() {
        let max_l = blocks.len().min(h + 96);
        let Some(l) = (h..max_l).rev().find(|&l| ends(h, l)) else { continue };
        if is_valid_loop_region(blocks, targets, h, l) && best.is_none_or(|(bh, bl)| l - h < bl - bh) {
            best = Some((h, l));
        }
    }
    best
}

pub fn step_region_loop(blocks: &mut Vec<Block>) -> bool {
    let targets: Vec<Vec<u64>> = blocks.iter().map(block_targets).collect();
    let best = find_best_natural(blocks, &targets);
    if let Some(rot) = crate::unrotate::find_best_rotated(blocks, &targets)
        && best.is_none_or(|(bh, bl)| rot.l - rot.h <= bl - bh)
    {
        crate::unrotate::reduce_rotated(blocks, &targets, rot);
        return true;
    }
    let Some((h, l)) = best.or_else(|| find_best_inner_jump(blocks, &targets)) else { return false };
    let head = blocks[h].start;
    let do_cond = match &blocks[l].term {
        Term::Cond { cond, neg, target } if *target == head => Some((cond.clone(), neg.clone())),
        _ => None,
    };
    let exit_opt =
        if do_cond.is_some() { blocks.get(l + 1).map(|b| b.start) } else { choose_exit(blocks, &targets, h, l) };
    let pure_while_neg = if do_cond.is_none()
        && blocks[h].stmts.is_empty()
        && l > h
        && let Term::Cond { ref neg, target, .. } = blocks[h].term
        && Some(target) == exit_opt
        && !targets[h + 1..=l].iter().any(|bt| bt.contains(&blocks[h + 1].start))
    {
        Some(neg.clone())
    } else {
        None
    };

    let start_idx = h + usize::from(pure_while_neg.is_some());
    let mut chunks: Vec<(u64, Vec<String>)> = Vec::with_capacity(l - start_idx + 1);
    for idx in start_idx..=l {
        let mut lines = blocks[idx].stmts.clone();
        if let Some(exit) = exit_opt {
            rewrite_breaks(&mut lines, exit);
        }
        let next_in_region = (idx < l).then(|| blocks[idx + 1].start);
        match &blocks[idx].term {
            Term::Fall | Term::Switch { .. } => {}
            Term::Return(ret) => {
                if !ret.is_empty() {
                    lines.push(ret.clone());
                }
            }
            Term::Jump(t) => {
                if idx == l && *t == head || next_in_region == Some(*t) {
                } else if Some(*t) == exit_opt {
                    lines.push("break;".to_owned());
                } else {
                    lines.push(format!("goto L_{t:x};"));
                }
            }
            Term::Cond { cond, target, .. } => {
                if (idx == l && *target == head) || next_in_region == Some(*target) {
                } else if Some(*target) == exit_opt {
                    lines.push(format!("if ({}) break;", trim_parens(cond)));
                } else {
                    lines.push(format!("if ({}) goto L_{target:x};", trim_parens(cond)));
                }
            }
        }
        if idx == l && falls_out(&blocks[l], head) {
            let next = blocks[l + 1].start;
            lines.push(if Some(next) == exit_opt { "break;".to_owned() } else { format!("goto L_{next:x};") });
        }
        chunks.push((blocks[idx].start, lines));
    }

    let joined: String = chunks.iter().flat_map(|(_, ls)| ls.iter().cloned()).collect::<Vec<_>>().join("\n");
    let mut body = Vec::new();
    for (pos, (addr, lines)) in chunks.into_iter().enumerate() {
        if pos > 0 && joined.contains(&format!("goto L_{addr:x};")) {
            body.push(format!("L_{addr:x}:"));
        }
        body.extend(lines);
    }

    if let Some((cond, neg)) = do_cond {
        blocks[h].stmts = tested_at_end(body, head, &cond, &neg);
        blocks[h].term = Term::Fall;
    } else {
        blocks[h].stmts = tested_at_head(body, head, pure_while_neg.as_deref().unwrap_or("1"));
        blocks[h].term = exit_opt.map_or(Term::Return(String::new()), Term::Jump);
    }
    blocks.drain(h + 1..=l);
    true
}
