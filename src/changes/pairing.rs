/*
 * XRef — `changes`: pairing every function of two builds once, in passes
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Pass 1 pairs the functions whose code hash (`match`'s instruction stream with addresses
//! abstracted) is the same non-zero value in both builds, several with one hash by the locations
//! and strings they refer to and then in address order.
//! Pass 2 pairs the rest through a panic location (at the line it has in NEW, [`Lines`]) or a
//! string they share, unless more than [`COMMON`] of them in a build have it: each candidate
//! is scored with `match`'s `score_pair`, and only mutual best matches that no other candidate
//! ties are kept. Pass 3 ([`super::callsite`]) pairs by the call sites of the pairs of
//! pass 1, and pass 4 ([`super::calls`]) decides the ties of pass 2 by the calls to and from
//! the tied functions. What is left is new (in NEW only) or removed (in OLD only).

use std::collections::{HashMap, HashSet, VecDeque};
use std::hash::{Hash, Hasher};

use rayon::prelude::*;

use super::lines::{Lines, Moved};
use crate::matching::{FnSig, Freqs, score_of};

/// A key shared by more than this many of the functions pass 1 left, on either side, does not
/// propose candidates. One inlined `unwrap` gives its location to hundreds of functions, and
/// those are told apart by the rest of their evidence: the score decides, and a tie pairs
/// nothing. The functions pass 1 paired do not count: what is left of a large group after it is
/// a short list of candidates.
const COMMON: usize = 512;
/// Below this score a mutual best match is not kept: one shared exact panic location scores 40
/// to 80 with `score_pair`, a size bonus and the callee count on top.
pub const MIN_SCORE: u64 = 50;
/// Below this score a kept pairing is marked low.
pub const CONFIDENT: u64 = 100;
/// A runner-up at this percentage of the best score or more marks a kept pairing low: the
/// default `--ambiguity-ratio` of `match`.
const AMBIGUOUS_PERCENT: u64 = 95;

/// What paired two functions whose code differs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum By {
    /// Pass 2: the score of their evidence, a strict best on both sides.
    Evidence,
    /// Pass 3: called at the same place of a function whose code did not change.
    CallSite,
    /// Pass 4: a tie of the score, decided by the callers and callees they both have.
    Calls,
}

impl By {
    pub const fn words(self) -> &'static str {
        match self {
            Self::Evidence => "evidence",
            Self::CallSite => "call site",
            Self::Calls => "calls",
        }
    }
}

/// A function of OLD (`old`) paired with one of NEW (`new`), with the score of its evidence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pair {
    pub old: usize,
    pub new: usize,
    pub score: u64,
    /// The score is under [`CONFIDENT`], or a runner-up on either side comes close to it.
    pub low: bool,
    pub by: By,
}

/// Every function of both builds, each in one list. Indices are into the signature slices.
#[derive(Debug, Default)]
pub struct Pairing {
    /// Same code in both builds.
    pub same: Vec<(usize, usize)>,
    /// Paired by evidence; their code differs.
    pub matched: Vec<Pair>,
    /// In OLD only.
    pub removed: Vec<usize>,
    /// In NEW only.
    pub added: Vec<usize>,
    /// What pass 2 scored: for an OLD function, the NEW functions sharing a key with it.
    pub scored: Vec<(usize, Vec<(usize, u64)>)>,
}

impl Pairing {
    /// For every function of OLD and of NEW, the best score pass 2 gave it against a function
    /// that is unpaired now: 0 for a paired function and for one sharing no key with any.
    pub fn closest(&self, old: usize, new: usize) -> (Vec<u64>, Vec<u64>) {
        let (mut free_old, mut free_new) = (vec![false; old], vec![false; new]);
        for &at in &self.removed {
            free_old[at] = true;
        }
        for &at in &self.added {
            free_new[at] = true;
        }
        let (mut of_old, mut of_new) = (vec![0; old], vec![0; new]);
        for (o, list) in self.scored.iter().filter(|(o, _)| free_old[*o]) {
            for &(n, score) in list.iter().filter(|(n, _)| free_new[*n]) {
                of_old[*o] = score.max(of_old[*o]);
                of_new[n] = score.max(of_new[n]);
            }
        }
        (of_old, of_new)
    }
}

/// The functions of one build whose code hash no other function of it has. Copies of one code
/// are paired in address order by pass 1, so only these are the same function for certain.
pub(super) fn alone(sigs: &[FnSig]) -> Vec<bool> {
    let mut held: HashMap<u64, usize> = HashMap::new();
    for sig in sigs {
        *held.entry(sig.code_hash).or_default() += 1;
    }
    sigs.iter().map(|sig| held.get(&sig.code_hash) == Some(&1)).collect()
}

pub fn pair(old: &[FnSig], new: &[FnSig]) -> Pairing {
    let (same, lines) = same_code(old, new);
    let mut taken_old = vec![false; old.len()];
    let mut taken_new = vec![false; new.len()];
    for &(o, n) in &same {
        taken_old[o] = true;
        taken_new[n] = true;
    }
    let rest_old: Vec<usize> = (0..old.len()).filter(|&o| !taken_old[o]).collect();
    let rest_new: Vec<usize> = (0..new.len()).filter(|&n| !taken_new[n]).collect();
    // OLD's unpaired functions with their locations at NEW's lines.
    let moved: Vec<Moved> = rest_old.iter().map(|&o| lines.rewrite(&old[o])).collect();
    let mut scored = candidates(&moved, new, &rest_new);
    for (o, _) in &mut scored {
        *o = rest_old[*o];
    }
    let matched = mutual(&scored);
    for p in &matched {
        taken_old[p.old] = true;
        taken_new[p.new] = true;
    }
    Pairing {
        same,
        matched,
        removed: (0..old.len()).filter(|&o| !taken_old[o]).collect(),
        added: (0..new.len()).filter(|&n| !taken_new[n]).collect(),
        scored,
    }
}

/// Pass 1: functions with one non-zero code hash on both sides, and how the lines of OLD moved,
/// read from those whose code no other function has. Copies of one code are paired by
/// [`copies`].
fn same_code(old: &[FnSig], new: &[FnSig]) -> (Vec<(usize, usize)>, Lines) {
    let group = |sigs: &[FnSig]| {
        let mut by_hash: HashMap<u64, Vec<usize>> = HashMap::new();
        for (at, sig) in sigs.iter().enumerate().filter(|(_, s)| s.code_hash != 0) {
            by_hash.entry(sig.code_hash).or_default().push(at);
        }
        for list in by_hash.values_mut() {
            list.sort_by_key(|&at| sigs[at].range.start);
        }
        by_hash
    };
    let (mine, theirs) = (group(old), group(new));
    let shared: Vec<(&Vec<usize>, &Vec<usize>)> =
        mine.iter().filter_map(|(hash, olds)| Some((olds, theirs.get(hash)?))).collect();
    let single = |(olds, news): &&(&Vec<usize>, &Vec<usize>)| olds.len() == 1 && news.len() == 1;
    let mut out: Vec<(usize, usize)> = shared.iter().filter(single).map(|(olds, news)| (olds[0], news[0])).collect();
    let lines = Lines::read(old, new, &out);
    for (olds, news) in shared.iter().filter(|group| !single(group)) {
        out.extend(copies((old, new), olds, news, &lines));
    }
    out.sort_unstable();
    (out, lines)
}

/// The pairs among the copies of one code, `olds` and `news` in address order. The copies that
/// refer to the same locations and strings are paired first, with the locations of OLD at
/// NEW's lines: when one copy of several changed, the others still pair with themselves. What
/// that does not tell apart is paired in address order.
fn copies(sigs: (&[FnSig], &[FnSig]), olds: &[usize], news: &[usize], lines: &Lines) -> Vec<(usize, usize)> {
    let told = |sig: &FnSig| {
        let mut hasher = std::hash::DefaultHasher::new();
        (&sig.locs, &sig.strings).hash(&mut hasher);
        hasher.finish()
    };
    let mut by_evidence: HashMap<u64, VecDeque<usize>> = HashMap::new();
    for &n in news {
        by_evidence.entry(told(&sigs.1[n])).or_default().push_back(n);
    }
    let mut out = Vec::new();
    let mut left_old = Vec::new();
    for &o in olds {
        // A location that is at one of two lines tells no copy apart for certain.
        let moved = lines.rewrite(&sigs.0[o]);
        let known = moved.either.is_empty().then(|| told(&moved.sig));
        let same = known.and_then(|evidence| by_evidence.get_mut(&evidence)).and_then(VecDeque::pop_front);
        match same {
            Some(n) => out.push((o, n)),
            None => left_old.push(o),
        }
    }
    let mut left_new: Vec<usize> = by_evidence.into_values().flatten().collect();
    left_new.sort_by_key(|&n| sigs.1[n].range.start);
    out.extend(left_old.into_iter().zip(left_new));
    out
}

/// Evidence two builds of one function keep: a source location (not of the standard library)
/// and a string.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Key<'a> {
    Location(&'a str, u32),
    Text(u64),
}

fn keys(sig: &FnSig) -> impl Iterator<Item = Key<'_>> {
    let located = sig.locs.iter().filter(|(file, _)| !file.starts_with("/rustc/"));
    located.map(|(file, line)| Key::Location(file, *line)).chain(sig.strings.iter().map(|&h| Key::Text(h)))
}

/// The keys of an OLD function at NEW's lines: a location that is at one of two lines is a key
/// at both.
fn moved_keys(moved: &Moved) -> impl Iterator<Item = Key<'_>> {
    let either = moved.either.iter().flat_map(|(file, under, over)| [(file, *under), (file, *over)]);
    keys(&moved.sig).chain(either.map(|(file, line)| Key::Location(file, line)))
}

/// Key -> the functions that have it, each once: `keyed` gives every function with its keys.
fn index<'a, K: Iterator<Item = Key<'a>>>(keyed: impl Iterator<Item = (usize, K)>) -> HashMap<Key<'a>, Vec<usize>> {
    let mut by_key: HashMap<Key<'a>, Vec<usize>> = HashMap::new();
    for (at, keys) in keyed {
        for key in keys {
            let list = by_key.entry(key).or_default();
            if list.last() != Some(&at) {
                list.push(at);
            }
        }
    }
    by_key
}

/// Pass 2: for each unpaired OLD function (`old`, at NEW's lines), the unpaired NEW functions
/// sharing with it a key that at most [`COMMON`] functions of each build have, scored, best
/// first. The index of an OLD function is its place in `old`.
fn candidates(old: &[Moved], new: &[FnSig], rest_new: &[usize]) -> Vec<(usize, Vec<(usize, u64)>)> {
    let mine = index(old.iter().enumerate().map(|(at, moved)| (at, moved_keys(moved))));
    let theirs = index(rest_new.iter().map(|&at| (at, keys(&new[at]))));
    let freqs = Freqs::from_sigs(new);
    old.par_iter()
        .enumerate()
        .map(|(o, moved)| {
            // A set: the functions that share several keys with this one are held once each.
            let found: HashSet<usize> = moved_keys(moved)
                .filter(|key| mine.get(key).is_some_and(|list| list.len() <= COMMON))
                .filter_map(|key| theirs.get(&key).filter(|list| list.len() <= COMMON))
                .flatten()
                .copied()
                .collect();
            let mut scored: Vec<(usize, u64)> = found
                .into_iter()
                .map(|n| (n, score_of(&moved.against(&new[n]), &new[n], &freqs)))
                .filter(|&(_, score)| score > 0)
                .collect();
            scored.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
            (o, scored)
        })
        .collect()
}

/// Whether `second` comes within [`AMBIGUOUS_PERCENT`] of `best`.
pub(super) const fn close(best: u64, second: u64) -> bool {
    second.saturating_mul(100) >= best.saturating_mul(AMBIGUOUS_PERCENT)
}

/// The pairs each side picks as its strict best: `scored` holds, for each OLD function, its NEW
/// candidates with their scores, best first.
pub fn mutual(scored: &[(usize, Vec<(usize, u64)>)]) -> Vec<Pair> {
    // NEW function -> (best score, runner-up score, OLD function with the best score).
    let mut best_of_new: HashMap<usize, (u64, u64, usize)> = HashMap::new();
    for (o, list) in scored {
        for &(n, score) in list {
            let entry = best_of_new.entry(n).or_insert((0, 0, usize::MAX));
            if score > entry.0 {
                *entry = (score, entry.0, *o);
            } else if score > entry.1 {
                entry.1 = score;
            }
        }
    }
    let mut out: Vec<Pair> = scored
        .iter()
        .filter_map(|(o, list)| {
            let &(n, score) = list.first()?;
            let second = list.get(1).map_or(0, |&(_, s)| s);
            let &(theirs, their_second, picked) = best_of_new.get(&n)?;
            let kept = score >= MIN_SCORE && score > second && picked == *o && theirs > their_second;
            kept.then(|| Pair {
                old: *o,
                new: n,
                score,
                low: score < CONFIDENT || close(score, second) || close(score, their_second),
                by: By::Evidence,
            })
        })
        .collect();
    out.sort_by_key(|p| p.old);
    out
}
