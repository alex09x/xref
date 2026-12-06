/*
 * XRef — `changes`: pairing a function by the call site of a caller that did not change
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Pass 3 pairs what the first two passes left by where it is called from. A function with the
//! same code in both builds, every instruction as long as it was, makes its calls at the same
//! offsets, so what OLD calls at one of them is, in NEW, what is called at the same one. Only a
//! caller that no other function of its build shares the code hash of is read: copies of one
//! code may call other functions. The call graph holds the calls it resolved to a function of the image,
//! so an offset that only one build has a call at says nothing, and the other offsets of that
//! caller still do. A pair is kept when every such call site of both functions names the same
//! pair.

use std::collections::{BTreeSet, HashMap, HashSet};

use super::pairing::{By, Pair, Pairing, alone};
use crate::graph::CallGraph;
use crate::matching::{FnSig, Freqs, score_of};

/// The calls `caller` makes: the offset of each in the caller and the callee.
fn calls(graph: &CallGraph, caller: &FnSig) -> impl Iterator<Item = (u64, u64)> {
    let start = caller.range.start;
    let listed = graph.callees.get(&start).map(Vec::as_slice).unwrap_or_default();
    listed.iter().map(move |&(site, callee)| (site - start, callee))
}

/// The index of each function of one build by its address.
pub(super) fn by_start(sigs: &[FnSig]) -> HashMap<u64, usize> {
    sigs.iter().enumerate().map(|(at, sig)| (sig.range.start, at)).collect()
}

/// The pairs of unpaired functions (`free`, OLD then NEW) that the call sites of `same` callers
/// name, each function in one pair at most.
pub fn pairs(
    sigs: (&[FnSig], &[FnSig]),
    graphs: (&CallGraph, &CallGraph),
    same: &[(usize, usize)],
    free: (&[bool], &[bool]),
) -> Vec<(usize, usize)> {
    let (old, new) = sigs;
    let (alone_old, alone_new) = (alone(old), alone(new));
    let (at_old, at_new) = (by_start(old), by_start(new));
    let mut forward: HashMap<usize, BTreeSet<usize>> = HashMap::new();
    let mut backward: HashMap<usize, BTreeSet<usize>> = HashMap::new();
    // A call site whose other side is paired already speaks against any pair for this side.
    let mut refused: (HashSet<usize>, HashSet<usize>) = (HashSet::new(), HashSet::new());
    // The code hash reads the operands of an instruction, not how long it is encoded: only with
    // the same layout is an offset the same instruction in both.
    let read = |&&(o, n): &&(usize, usize)| alone_old[o] && alone_new[n] && old[o].layout == new[n].layout;
    for &(o, n) in same.iter().filter(read) {
        let theirs: HashMap<u64, u64> = calls(graphs.1, &new[n]).collect();
        for (offset, callee) in calls(graphs.0, &old[o]) {
            let Some(other) = theirs.get(&offset) else { continue };
            let (Some(&was), Some(&is)) = (at_old.get(&callee), at_new.get(other)) else { continue };
            match (free.0[was], free.1[is]) {
                (true, true) => {
                    forward.entry(was).or_default().insert(is);
                    backward.entry(is).or_default().insert(was);
                }
                (true, false) => {
                    refused.0.insert(was);
                }
                (false, true) => {
                    refused.1.insert(is);
                }
                (false, false) => {}
            }
        }
    }
    let mut out: Vec<(usize, usize)> = forward
        .iter()
        .filter_map(|(&was, found)| {
            let &is = found.first().filter(|_| found.len() == 1)?;
            let agreed = backward.get(&is).is_some_and(|back| back.len() == 1);
            (agreed && !refused.0.contains(&was) && !refused.1.contains(&is)).then_some((was, is))
        })
        .collect();
    out.sort_unstable();
    out
}

/// Pass 3 over `pairing`: the functions it pairs leave `removed` and `added`.
pub fn extend(pairing: &mut Pairing, sigs: (&[FnSig], &[FnSig]), graphs: (&CallGraph, &CallGraph)) {
    let (old, new) = sigs;
    let (mut free_old, mut free_new) = (vec![false; old.len()], vec![false; new.len()]);
    for &at in &pairing.removed {
        free_old[at] = true;
    }
    for &at in &pairing.added {
        free_new[at] = true;
    }
    let found = pairs(sigs, graphs, &pairing.same, (&free_old, &free_new));
    if found.is_empty() {
        return;
    }
    let freqs = Freqs::from_sigs(new);
    for &(o, n) in &found {
        (free_old[o], free_new[n]) = (false, false);
        let score = score_of(&old[o], &new[n], &freqs);
        pairing.matched.push(Pair { old: o, new: n, score, low: false, by: By::CallSite });
    }
    pairing.matched.sort_by_key(|p| p.old);
    pairing.removed.retain(|&at| free_old[at]);
    pairing.added.retain(|&at| free_new[at]);
}
