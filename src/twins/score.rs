/*
 * XRef — Twin score of two functions of one build and the differences between them
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Scores a candidate against the query by evidence kind (panic locations, strings, control-flow
//! shape, instruction classes, immediates, callees) and lists what differs. Callees count as
//! equal when they are the same function or are twins themselves, judged one level down
//! without their own callees.

use std::collections::{BTreeSet, HashMap};
use std::sync::Mutex;

use super::pairing::max_pairing;
use super::report::{CalleeDiff, Parts, SetDiff};
use super::shape::{Shape, cfg_similarity, sequence_similarity, shape};
use crate::image::Image;
use crate::matching::FnSig;

/// Weights of the evidence kinds, strongest first.
const W_LOCS: f64 = 30.0;
const W_STRINGS: f64 = 15.0;
const W_CLASSES: f64 = 25.0;
const W_CFG: f64 = 15.0;
const W_IMMS: f64 = 5.0;
const W_CALLEES: f64 = 10.0;
/// Score at which two callees count as twins of each other.
pub(super) const CALLEE_TWIN: f64 = 0.75;
/// Differing callees compared pairwise at most on each side.
const MAX_CALLEE_PAIRS: usize = 16;

/// A function with what the twin score reads.
pub(super) struct Profile<'a> {
    pub sig: &'a FnSig,
    pub shape: Shape,
}

impl<'a> Profile<'a> {
    pub(super) fn new(image: &Image, sig: &'a FnSig) -> Self {
        Self { sig, shape: shape(image, &sig.range) }
    }
}

/// `|a ∩ b| / |a ∪ b|`; `None` when neither side has any.
fn jaccard<T: Ord + Clone>(a: &[T], b: &[T]) -> Option<f64> {
    let a: BTreeSet<T> = a.iter().cloned().collect();
    let b: BTreeSet<T> = b.iter().cloned().collect();
    let union = a.union(&b).count();
    if union == 0 {
        return None;
    }
    let shared = a.intersection(&b).count();
    Some(f64::from(u32::try_from(shared).unwrap_or(0)) / f64::from(u32::try_from(union).unwrap_or(u32::MAX)))
}

/// Every part but the callees.
fn own_parts(q: &Profile, c: &Profile) -> Parts {
    Parts {
        locations: jaccard(&q.sig.locs, &c.sig.locs),
        strings: jaccard(&q.sig.strings, &c.sig.strings),
        classes: Some(sequence_similarity(&q.shape, &c.shape)),
        cfg: Some(cfg_similarity(&q.shape, &c.shape)),
        immediates: jaccard(&q.sig.imms, &c.sig.imms),
        callees: None,
    }
}

/// Weighted mean of the parts present.
pub(super) fn total(p: &Parts) -> f64 {
    let parts = [
        (p.locations, W_LOCS),
        (p.strings, W_STRINGS),
        (p.classes, W_CLASSES),
        (p.cfg, W_CFG),
        (p.immediates, W_IMMS),
        (p.callees, W_CALLEES),
    ];
    let (sum, weight) =
        parts.iter().filter_map(|&(v, w)| v.map(|v| (v * w, w))).fold((0.0, 0.0), |(s, t), (v, w)| (s + v, t + w));
    if weight > 0.0 { sum / weight } else { 0.0 }
}

/// Looks functions up by start address and scores callee pairs, keeping the shapes and pair
/// scores for the whole query: candidates sharing differing callees reuse them.
pub(super) struct Lookup<'a> {
    image: &'a Image,
    sigs: &'a [FnSig],
    by_start: &'a HashMap<u64, usize>,
    shapes: Mutex<HashMap<u64, Shape>>,
    pairs: Mutex<HashMap<(u64, u64), Option<f64>>>,
}

impl<'a> Lookup<'a> {
    pub(super) fn new(image: &'a Image, sigs: &'a [FnSig], by_start: &'a HashMap<u64, usize>) -> Self {
        Self { image, sigs, by_start, shapes: Mutex::default(), pairs: Mutex::default() }
    }

    fn profile(&self, start: u64) -> Option<Profile<'a>> {
        let sig = &self.sigs[*self.by_start.get(&start)?];
        let cached = self.shapes.lock().ok().and_then(|m| m.get(&start).cloned());
        let shape = cached.unwrap_or_else(|| {
            let s = shape(self.image, &sig.range);
            if let Ok(mut m) = self.shapes.lock() {
                m.insert(start, s.clone());
            }
            s
        });
        Some(Profile { sig, shape })
    }

    /// Own-parts score of two callees (symmetric); `None` when either is not an analyzed function.
    fn pair(&self, a: u64, b: u64) -> Option<f64> {
        let key = (a.min(b), a.max(b));
        if let Some(&s) = self.pairs.lock().ok().as_ref().and_then(|m| m.get(&key)) {
            return s;
        }
        let s = self.profile(key.0).zip(self.profile(key.1)).map(|(l, r)| total(&own_parts(&l, &r)));
        if let Ok(mut m) = self.pairs.lock() {
            m.insert(key, s);
        }
        s
    }
}

/// The scored comparison of one candidate.
pub(super) struct Scored {
    pub parts: Parts,
    pub score: f64,
    pub callees: Vec<CalleeDiff>,
    pub immediates: SetDiff,
    pub displacements: SetDiff,
    pub block_delta: i64,
}

fn set_diff(a: &[u64], b: &[u64]) -> SetDiff {
    let a: BTreeSet<u64> = a.iter().copied().collect();
    let b: BTreeSet<u64> = b.iter().copied().collect();
    SetDiff { query_only: a.difference(&b).copied().collect(), candidate_only: b.difference(&a).copied().collect() }
}

/// Pairs the callees only one side calls (the first [`MAX_CALLEE_PAIRS`] of each side); a pair
/// is a twin when its own score reaches [`CALLEE_TWIN`], and as many twins as possible are
/// paired. Returns the matched share (equal plus twin) and every differing callee.
pub(super) fn callees(q: &FnSig, c: &FnSig, look: &Lookup) -> (Option<f64>, Vec<CalleeDiff>) {
    let diff = set_diff(&q.callees, &c.callees);
    let equal = q.callees.iter().filter(|x| c.callees.contains(x)).count();
    let most = q.callees.len().max(c.callees.len());
    if most == 0 {
        return (None, Vec::new());
    }
    let left: Vec<u64> = diff.query_only.iter().copied().take(MAX_CALLEE_PAIRS).collect();
    let right: Vec<u64> = diff.candidate_only.iter().copied().take(MAX_CALLEE_PAIRS).collect();
    let scores: Vec<Vec<Option<f64>>> = left
        .iter()
        .map(|&qa| right.iter().map(|&ca| look.pair(qa, ca).filter(|&s| s >= CALLEE_TWIN)).collect())
        .collect();
    let paired = max_pairing(&scores);
    let mut used = vec![false; right.len()];
    let mut out = Vec::new();
    let mut twins = 0usize;
    for (li, &qa) in diff.query_only.iter().enumerate() {
        match paired.get(li).copied().flatten() {
            Some(ri) => {
                used[ri] = true;
                twins += 1;
                let score = scores[li][ri];
                out.push(CalleeDiff { query: Some(qa), candidate: Some(right[ri]), relation: "twin", score });
            }
            None => out.push(CalleeDiff { query: Some(qa), candidate: None, relation: "query only", score: None }),
        }
    }
    for (ri, &a) in diff.candidate_only.iter().enumerate() {
        if !used.get(ri).copied().unwrap_or(false) {
            out.push(CalleeDiff { query: None, candidate: Some(a), relation: "candidate only", score: None });
        }
    }
    let matched = f64::from(u32::try_from(equal + twins).unwrap_or(0));
    (Some(matched / f64::from(u32::try_from(most).unwrap_or(u32::MAX))), out)
}

/// Scores `c` as a twin of `q`.
pub(super) fn score(q: &Profile, c: &Profile, look: &Lookup) -> Scored {
    let mut parts = own_parts(q, c);
    let (callee_part, callee_diffs) = callees(q.sig, c.sig, look);
    parts.callees = callee_part;
    let blocks = |s: &Shape| i64::try_from(s.blocks).unwrap_or(i64::MAX);
    Scored {
        score: total(&parts),
        parts,
        callees: callee_diffs,
        immediates: set_diff(&q.sig.imms, &c.sig.imms),
        displacements: set_diff(&q.sig.disps, &c.sig.disps),
        block_delta: blocks(&c.shape) - blocks(&q.shape),
    }
}

#[cfg(test)]
mod tests {
    use super::{Parts, jaccard, total};

    #[test]
    fn twins_total_ignores_absent_evidence_and_weights_the_rest() {
        assert_eq!(jaccard::<u64>(&[], &[]), None);
        assert_eq!(jaccard(&[1u64, 2], &[2, 3]), Some(1.0 / 3.0));
        let none = Parts::default();
        assert!(total(&none).abs() < 1e-9);
        let structural = Parts { classes: Some(1.0), cfg: Some(0.5), ..Parts::default() };
        assert!((total(&structural) - (25.0 + 7.5) / 40.0).abs() < 1e-9);
    }
}
