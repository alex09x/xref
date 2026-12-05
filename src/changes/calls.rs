/*
 * XRef — `changes`: telling tied candidates apart by the calls to and from them
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Pass 4 looks again at what pass 2 scored and left: a function whose best candidates tie.
//! Handlers of one family, and copies of one generic function, share their locations, strings
//! and constants. What calls them and what they call differs. Among the candidates within a tie
//! of the best score, the one with the most callers and callees this function has too is its
//! pair, when no other candidate has as many and the choice is the same from the other side.
//! A caller or a callee is the same one in both builds when it is in a pair. Pass 1 does not
//! say for certain which copy of one code is which: such a function is known by its code, paired
//! or not, and all the copies count as one. Each round's pairs count in the next.

use std::collections::HashMap;

use super::callsite::by_start;
use super::pairing::{By, MIN_SCORE, Pair, Pairing, alone, close};
use crate::graph::CallGraph;
use crate::matching::FnSig;

/// Rounds after which pass 4 stops even if the last one still paired something.
const ROUNDS: usize = 8;

/// What a function is known by in both builds: the pair it is in (`false`, the index of its NEW
/// function), or the code it shares with other functions (`true`, the code hash).
type Known = (bool, u64);

/// A function next to another one in the call graph: one it calls (`true`) or one calling it.
type Near = (bool, Known);

/// One build as pass 4 reads it: its functions, their calls, and the index of each by address.
struct Build<'a> {
    sigs: &'a [FnSig],
    graph: &'a CallGraph,
    at: HashMap<u64, usize>,
}

impl<'a> Build<'a> {
    fn new(sigs: &'a [FnSig], graph: &'a CallGraph) -> Self {
        Self { sigs, graph, at: by_start(sigs) }
    }

    /// What the callers and the callees of the function `of` are known by, sorted, each once.
    fn near(&self, of: usize, known: &[Option<Known>]) -> Vec<Near> {
        let start = self.sigs[of].range.start;
        let by = |callee: bool, other: &u64| Some((callee, known[*self.at.get(other)?]?));
        let calling = self.graph.callers.get(&start).into_iter().flatten().filter_map(|(_, from)| by(false, from));
        let called = self.graph.callees.get(&start).into_iter().flatten().filter_map(|(_, to)| by(true, to));
        let mut found: Vec<Near> = calling.chain(called).collect();
        found.sort_unstable();
        found.dedup();
        found
    }
}

/// Which function of the other build each function is paired with, and what it is known by.
struct Links {
    to_new: Vec<Option<usize>>,
    to_old: Vec<Option<usize>>,
    known_old: Vec<Option<Known>>,
    known_new: Vec<Option<Known>>,
}

impl Links {
    fn join(&mut self, old: usize, new: usize, by: Known) {
        (self.to_new[old], self.to_old[new]) = (Some(new), Some(old));
        (self.known_old[old], self.known_new[new]) = (Some(by), Some(by));
    }
}

/// The one of `scored` (best first) that is `free`, within a tie of the best score of the whole
/// list, and has the highest count, when that count is above zero and no other has it. A
/// candidate under [`MIN_SCORE`] is none, however close to the best it is. So is one far under a
/// best candidate that another function took: it never tied.
pub(super) fn chosen(
    scored: &[(usize, u64)],
    free: impl Fn(usize) -> bool,
    count: impl Fn(usize) -> usize,
) -> Option<(usize, u64)> {
    let &(_, best) = scored.first().filter(|(_, best)| *best >= MIN_SCORE)?;
    let near = scored.iter().filter(|(at, score)| *score >= MIN_SCORE && close(best, *score) && free(*at));
    // The candidate with the highest count so far, that count, and whether another one has it.
    let mut top: Option<((usize, u64), usize, bool)> = None;
    for &found in near {
        let shared = count(found.0);
        top = match top {
            Some((_, most, _)) if shared < most => top,
            Some((first, most, _)) if shared == most => Some((first, most, true)),
            _ => Some((found, shared, false)),
        };
    }
    top.filter(|&(_, most, tied)| most > 0 && !tied).map(|(found, ..)| found)
}

/// Pass 4 over `pairing`: the functions it pairs leave `removed` and `added`.
pub fn extend(pairing: &mut Pairing, sigs: (&[FnSig], &[FnSig]), graphs: (&CallGraph, &CallGraph)) {
    let (old, new) = (Build::new(sigs.0, graphs.0), Build::new(sigs.1, graphs.1));
    let (alone_old, alone_new) = (alone(sigs.0), alone(sigs.1));
    let mut links = Links {
        to_new: vec![None; sigs.0.len()],
        to_old: vec![None; sigs.1.len()],
        known_old: vec![None; sigs.0.len()],
        known_new: vec![None; sigs.1.len()],
    };
    for &(o, n) in &pairing.same {
        let by = if alone_old[o] && alone_new[n] { (false, n as u64) } else { (true, sigs.0[o].code_hash) };
        links.join(o, n, by);
    }
    for p in &pairing.matched {
        links.join(p.old, p.new, (false, p.new as u64));
    }
    // A build with more copies of one code than the other has copies without a pair. Each is
    // known by its code as the paired ones are, so which copy pass 1 took changes no count.
    let copies = [(&mut links.known_old, sigs.0, &alone_old), (&mut links.known_new, sigs.1, &alone_new)];
    for (known, sigs, alone) in copies {
        for (at, sig) in sigs.iter().enumerate() {
            if known[at].is_none() && sig.code_hash != 0 && !alone[at] {
                known[at] = Some((true, sig.code_hash));
            }
        }
    }
    // What pass 2 scored, from NEW's side: best first, as the lists of OLD are.
    let mut of_new: HashMap<usize, Vec<(usize, u64)>> = HashMap::new();
    for (o, list) in &pairing.scored {
        for &(n, score) in list {
            of_new.entry(n).or_default().push((*o, score));
        }
    }
    for list in of_new.values_mut() {
        list.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    }
    for _ in 0..ROUNDS {
        // What is next to each function still unpaired, read once a round.
        let left_old = pairing.scored.iter().map(|(o, _)| *o).filter(|o| links.to_new[*o].is_none());
        let near_old: HashMap<usize, Vec<Near>> = left_old.map(|o| (o, old.near(o, &links.known_old))).collect();
        let left_new = of_new.keys().copied().filter(|n| links.to_old[*n].is_none());
        let near_new: HashMap<usize, Vec<Near>> = left_new.map(|n| (n, new.near(n, &links.known_new))).collect();
        // The callers and callees of `o` that `n` has too.
        let shared = |o: usize, n: usize| {
            let (Some(mine), Some(theirs)) = (near_old.get(&o), near_new.get(&n)) else { return 0 };
            mine.iter().filter(|other| theirs.binary_search(other).is_ok()).count()
        };
        // What a function of NEW chooses does not change within a round: asked once.
        let mut back: HashMap<usize, Option<usize>> = HashMap::new();
        let mut found: Vec<(usize, usize, u64)> = Vec::new();
        for (o, list) in pairing.scored.iter().filter(|(o, _)| links.to_new[*o].is_none()) {
            let Some((n, score)) = chosen(list, |n| links.to_old[n].is_none(), |n| shared(*o, n)) else { continue };
            let theirs = *back.entry(n).or_insert_with(|| {
                let list = of_new.get(&n).map_or(&[][..], Vec::as_slice);
                chosen(list, |other| links.to_new[other].is_none(), |other| shared(other, n)).map(|(other, _)| other)
            });
            if theirs == Some(*o) {
                found.push((*o, n, score));
            }
        }
        if found.is_empty() {
            break;
        }
        for (o, n, score) in found {
            links.join(o, n, (false, n as u64));
            pairing.matched.push(Pair { old: o, new: n, score, low: false, by: By::Calls });
        }
    }
    pairing.matched.sort_by_key(|p| p.old);
    pairing.removed.retain(|&at| links.to_new[at].is_none());
    pairing.added.retain(|&at| links.to_old[at].is_none());
}
