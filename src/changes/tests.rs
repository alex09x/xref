/*
 * XRef — `changes`: unit tests of the four pairing passes
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

use super::pairing::{By, MIN_SCORE, Pair, Pairing, mutual, pair};
use super::{calls, callsite};
use crate::graph::CallGraph;
use crate::matching::FnSig;

fn sig(start: u64, hash: u64, locs: &[(&str, u32)], strings: &[u64]) -> FnSig {
    FnSig {
        range: start..start + 0x40,
        locs: locs.iter().map(|&(file, line)| (file.to_owned(), line)).collect(),
        loc_order: 0,
        layout: 0,
        strings: strings.to_vec(),
        imms: Vec::new(),
        disps: Vec::new(),
        callees: Vec::new(),
        caller_files: Vec::new(),
        callee_files: Vec::new(),
        callee_imms64: Vec::new(),
        code_hash: hash,
    }
}

#[test]
fn changes_pairing_pairs_same_code_in_address_order_and_leaves_the_rest() {
    let old = [sig(0x200, 7, &[], &[]), sig(0x100, 7, &[], &[]), sig(0x300, 9, &[], &[]), sig(0x400, 0, &[], &[])];
    let new = [sig(0x900, 7, &[], &[]), sig(0x500, 7, &[], &[]), sig(0x700, 7, &[], &[]), sig(0x800, 0, &[], &[])];
    let found = pair(&old, &new);
    // 0x100 -> 0x500 and 0x200 -> 0x700: one hash pairs in address order; the third copy is new.
    assert_eq!(found.same, [(0, 2), (1, 1)]);
    assert!(found.matched.is_empty(), "nothing is left to pair by evidence: {:?}", found.matched);
    assert_eq!(found.removed, [2, 3], "another hash and a stub without one stay unpaired");
    assert_eq!(found.added, [0, 3]);
}

#[test]
fn changes_pairing_pairs_copies_of_one_code_by_what_they_refer_to_first() {
    // Two functions of OLD have one code and refer to different lines. The first of them changed
    // in NEW, so one copy is left: it is the second, whatever the order of the addresses says.
    let old = [sig(0x100, 7, &[("src/a.rs", 10)], &[]), sig(0x200, 7, &[("src/a.rs", 20)], &[])];
    let new = [sig(0x1100, 9, &[("src/a.rs", 10)], &[]), sig(0x1200, 7, &[("src/a.rs", 20)], &[])];
    let found = pair(&old, &new);
    assert_eq!(found.same, [(1, 1)]);
    let pairs: Vec<(usize, usize)> = found.matched.iter().map(|p| (p.old, p.new)).collect();
    assert_eq!(pairs, [(0, 0)], "the changed copy is paired by its location: {found:?}");
}

#[test]
fn changes_pairing_pairs_by_a_rare_location_or_string_and_not_by_a_tie() {
    let old = [
        sig(0x100, 1, &[("src/a.rs", 10)], &[]),
        sig(0x200, 2, &[("src/b.rs", 20)], &[]),
        sig(0x300, 3, &[], &[0xfeed]),
        sig(0x400, 4, &[("/rustc/x/core.rs", 5)], &[]),
    ];
    let new = [
        sig(0x1100, 11, &[("src/a.rs", 10)], &[]),
        sig(0x1200, 12, &[("src/b.rs", 20)], &[]),
        sig(0x1300, 13, &[("src/b.rs", 20)], &[]),
        sig(0x1400, 14, &[], &[0xfeed]),
        sig(0x1500, 15, &[("/rustc/x/core.rs", 5)], &[]),
    ];
    let found = pair(&old, &new);
    let pairs: Vec<(usize, usize)> = found.matched.iter().map(|p| (p.old, p.new)).collect();
    assert_eq!(pairs, [(0, 0), (2, 3)], "{found:?}");
    assert!(found.matched.iter().all(|p| p.score >= MIN_SCORE));
    assert_eq!(found.removed, [1, 3], "a tie and a standard-library location pair nothing");
    assert_eq!(found.added, [1, 2, 4]);
}

#[test]
fn changes_mutual_keeps_strict_mutual_best_matches_and_marks_close_ones_low() {
    let scored = vec![
        (0, vec![(10, 400), (11, 90)]),
        (1, vec![(10, 300)]),
        (2, vec![(12, 200), (13, 195)]),
        (3, vec![(14, 60)]),
        (4, vec![(15, 30)]),
        (5, vec![(16, 80), (17, 80)]),
    ];
    let kept = mutual(&scored);
    let expected = [
        Pair { old: 0, new: 10, score: 400, low: false, by: By::Evidence },
        Pair { old: 2, new: 12, score: 200, low: true, by: By::Evidence },
        Pair { old: 3, new: 14, score: 60, low: true, by: By::Evidence },
    ];
    assert_eq!(kept, expected, "1 loses 10 to 0, 4 is under the minimum, 5 is a tie");
}

/// A function without evidence: only its address and its code hash.
fn bare(start: u64, hash: u64) -> FnSig {
    sig(start, hash, &[], &[])
}

/// A call graph of `(caller, call site, callee)` edges.
fn graph(edges: &[(u64, u64, u64)]) -> CallGraph {
    let mut found = CallGraph::default();
    for &(caller, site, callee) in edges {
        found.callees.entry(caller).or_default().push((site, callee));
        found.callers.entry(callee).or_default().push((site, caller));
    }
    found
}

/// The pairs pass 3 adds to those of the first two passes, and what stays unpaired.
fn by_site(sigs: (&[FnSig], &[FnSig]), graphs: (&CallGraph, &CallGraph)) -> (Vec<(usize, usize)>, Vec<usize>) {
    let mut found = pair(sigs.0, sigs.1);
    assert!(found.matched.is_empty(), "no evidence in these functions: {found:?}");
    callsite::extend(&mut found, sigs, graphs);
    assert!(found.matched.iter().all(|p| p.by == By::CallSite && !p.low));
    (found.matched.iter().map(|p| (p.old, p.new)).collect(), found.removed)
}

#[test]
fn changes_call_sites_of_an_unchanged_caller_pair_what_it_calls() {
    // The caller at 0x100 has the same code in both builds and calls two changed functions. A
    // second unchanged caller, at 0x400, calls the second of them in OLD and another one in NEW.
    let old = [bare(0x100, 7), bare(0x200, 1), bare(0x300, 2), bare(0x400, 8), bare(0x500, 3)];
    let new = [bare(0x1100, 7), bare(0x1200, 11), bare(0x1300, 12), bare(0x1400, 8), bare(0x1500, 13)];
    let before = graph(&[(0x100, 0x110, 0x300), (0x100, 0x108, 0x200), (0x400, 0x408, 0x300)]);
    let after = graph(&[(0x1100, 0x1108, 0x1200), (0x1100, 0x1110, 0x1300), (0x1400, 0x1408, 0x1500)]);
    let (pairs, removed) = by_site((&old, &new), (&before, &after));
    assert_eq!(pairs, [(1, 1)], "0x200 is 0x1200; 0x300 is called where two functions of NEW are");
    assert_eq!(removed, [2, 4]);
    // NEW resolves only one of the two calls of 0x100 to a function: the other site says nothing,
    // and the one both builds have still pairs what it calls.
    let partial = graph(&[(0x1100, 0x1108, 0x1200)]);
    assert_eq!(by_site((&old, &new), (&before, &partial)).0, [(1, 1)]);
    // The code hash reads operands, not how long an instruction is encoded. A caller with an
    // instruction of another length in NEW has its calls at other offsets: it is not read.
    let mut longer = new;
    longer[0].layout = 1;
    assert_eq!(by_site((&old, &longer), (&before, &partial)).0, []);
}

#[test]
fn changes_call_sites_of_a_copied_caller_or_against_a_kept_pair_pair_nothing() {
    // Two functions of each build share the caller's code: which copy is which is not known.
    let old = [bare(0x100, 7), bare(0x180, 7), bare(0x200, 1)];
    let new = [bare(0x1100, 7), bare(0x1180, 7), bare(0x1200, 11)];
    let (before, after) = (graph(&[(0x100, 0x108, 0x200)]), graph(&[(0x1100, 0x1108, 0x1200)]));
    assert_eq!(by_site((&old, &new), (&before, &after)).0, []);
    // One caller says 0x200 is 0x1200. Another calls 0x200 where NEW calls a function that is
    // paired by its code already: the two sites disagree.
    let old = [bare(0x100, 9), bare(0x200, 1), bare(0x300, 5), bare(0x400, 6)];
    let new = [bare(0x1100, 9), bare(0x1200, 11), bare(0x1300, 5), bare(0x1400, 6)];
    let before = graph(&[(0x100, 0x108, 0x200), (0x400, 0x408, 0x200)]);
    let after = graph(&[(0x1100, 0x1108, 0x1300), (0x1400, 0x1408, 0x1200)]);
    assert_eq!(by_site((&old, &new), (&before, &after)), (vec![], vec![1]));
    // One caller says 0x200 is 0x1200. A second one calls 0x200 where NEW calls 0x1600, and NEW
    // resolves one call fewer in it: its other site still speaks against the pair.
    let old = [bare(0x100, 9), bare(0x200, 1), bare(0x400, 6), bare(0x500, 2)];
    let new = [bare(0x1100, 9), bare(0x1200, 11), bare(0x1400, 6), bare(0x1500, 12), bare(0x1600, 13)];
    let before = graph(&[(0x100, 0x108, 0x200), (0x400, 0x408, 0x200), (0x400, 0x410, 0x500)]);
    let after = graph(&[(0x1100, 0x1108, 0x1200), (0x1400, 0x1408, 0x1600)]);
    assert_eq!(by_site((&old, &new), (&before, &after)).0, []);
}

#[test]
fn changes_callers_decide_between_candidates_that_tie() {
    let sibling = |start: u64, hash: u64| sig(start, hash, &[("src/a.rs", 10)], &[]);
    let caller = |start: u64, hash: u64, file: &str| sig(start, hash, &[(file, 5)], &[]);
    let old = [
        sibling(0x100, 1),
        sibling(0x200, 2),
        sibling(0x500, 3),
        caller(0x300, 4, "src/p.rs"),
        caller(0x400, 5, "src/q.rs"),
    ];
    let new = [
        sibling(0x1100, 11),
        sibling(0x1200, 12),
        sibling(0x1500, 13),
        caller(0x1300, 14, "src/p.rs"),
        caller(0x1400, 15, "src/q.rs"),
    ];
    // In OLD p calls the first sibling and q the second. In NEW p calls the second by address
    // and q the first: the order of the addresses says nothing.
    let before = graph(&[(0x300, 0x308, 0x100), (0x400, 0x408, 0x200)]);
    let after = graph(&[(0x1300, 0x1308, 0x1200), (0x1400, 0x1408, 0x1100)]);
    let pairs =
        |found: &Pairing| -> Vec<(usize, usize, By)> { found.matched.iter().map(|p| (p.old, p.new, p.by)).collect() };
    let mut found = pair(&old, &new);
    assert_eq!(pairs(&found), [(3, 3, By::Evidence), (4, 4, By::Evidence)], "the siblings tie");
    calls::extend(&mut found, (&old, &new), (&before, &after));
    let expected = [(0, 1, By::Calls), (1, 0, By::Calls), (3, 3, By::Evidence), (4, 4, By::Evidence)];
    assert_eq!(pairs(&found), expected);
    assert_eq!((found.removed, found.added), (vec![2], vec![2]), "the third sibling has no caller in a pair");
}

#[test]
fn changes_callers_choose_no_candidate_under_the_minimum_score() {
    let count = |candidate: usize| if candidate == 1 { 3 } else { 1 };
    let any = |_: usize| true;
    assert_eq!(calls::chosen(&[(0, 60), (1, 58)], any, count), Some((1, 58)), "within the tie, the one with more");
    // 48 is within the tie of 50 and has more callers, but it is under the minimum.
    assert_eq!(calls::chosen(&[(0, MIN_SCORE), (1, MIN_SCORE - 2)], any, count), Some((0, MIN_SCORE)));
    assert_eq!(calls::chosen(&[(0, 60), (1, 58)], any, |_| 2), None, "as many callers");
    assert_eq!(calls::chosen(&[(0, 60), (1, 58)], any, |_| 0), None, "no caller in a pair");
    // The best candidate went to another function. What never tied with it is no candidate; what
    // did tie still is.
    let left = |candidate: usize| candidate != 0;
    assert_eq!(calls::chosen(&[(0, 300), (1, 60)], left, count), None);
    assert_eq!(calls::chosen(&[(0, 300), (1, 295), (2, 60)], left, count), Some((1, 295)));
}

#[test]
fn changes_callers_that_are_copies_of_one_code_decide_nothing() {
    // The two callers have the same code: pass 1 pairs them in address order, and NEW has them
    // in the other order.
    let sibling = |start: u64, hash: u64| sig(start, hash, &[("src/a.rs", 10)], &[]);
    let old = [sibling(0x100, 1), sibling(0x200, 2), bare(0x300, 7), bare(0x400, 7)];
    let new = [sibling(0x1100, 11), sibling(0x1200, 12), bare(0x1300, 7), bare(0x1400, 7)];
    let before = graph(&[(0x300, 0x308, 0x100), (0x400, 0x408, 0x200)]);
    let after = graph(&[(0x1300, 0x1308, 0x1200), (0x1400, 0x1408, 0x1100)]);
    let mut found = pair(&old, &new);
    calls::extend(&mut found, (&old, &new), (&before, &after));
    assert!(found.matched.is_empty(), "which copy is which is not known: {:?}", found.matched);
    // One sibling of each build is called from a copy of that code and the other from nothing:
    // whichever copy it is, the two are called from the same code.
    let (before, after) = (graph(&[(0x400, 0x408, 0x100)]), graph(&[(0x1300, 0x1308, 0x1200)]));
    let mut found = pair(&old, &new);
    calls::extend(&mut found, (&old, &new), (&before, &after));
    let pairs: Vec<(usize, usize, By)> = found.matched.iter().map(|p| (p.old, p.new, p.by)).collect();
    assert_eq!(pairs, [(0, 1, By::Calls)]);
    // NEW has one copy of that code and OLD two: pass 1 pairs the first of OLD, and the sibling
    // is called from the second. A copy without a pair is known by its code all the same.
    let fewer = [sibling(0x1100, 11), sibling(0x1200, 12), bare(0x1300, 7)];
    let mut found = pair(&old, &fewer);
    assert_eq!(found.same, [(2, 2)]);
    calls::extend(&mut found, (&old, &fewer), (&before, &after));
    let pairs: Vec<(usize, usize, By)> = found.matched.iter().map(|p| (p.old, p.new, p.by)).collect();
    assert_eq!(pairs, [(0, 1, By::Calls)]);
}

#[test]
fn changes_callees_decide_between_candidates_that_tie() {
    // Nothing calls the siblings. Each calls its own helper, and the helpers are paired by their
    // evidence: in NEW the second sibling by address calls the helper of the first.
    let sibling = |start: u64, hash: u64| sig(start, hash, &[("src/a.rs", 10)], &[]);
    let helper = |start: u64, hash: u64, file: &str| sig(start, hash, &[(file, 5)], &[]);
    let old = [sibling(0x100, 1), sibling(0x200, 2), helper(0x300, 4, "src/p.rs"), helper(0x400, 5, "src/q.rs")];
    let new =
        [sibling(0x1100, 11), sibling(0x1200, 12), helper(0x1300, 14, "src/p.rs"), helper(0x1400, 15, "src/q.rs")];
    let before = graph(&[(0x100, 0x108, 0x300), (0x200, 0x208, 0x400)]);
    let after = graph(&[(0x1100, 0x1108, 0x1400), (0x1200, 0x1208, 0x1300)]);
    let mut found = pair(&old, &new);
    calls::extend(&mut found, (&old, &new), (&before, &after));
    let pairs: Vec<(usize, usize, By)> = found.matched.iter().map(|p| (p.old, p.new, p.by)).collect();
    assert_eq!(pairs, [(0, 1, By::Calls), (1, 0, By::Calls), (2, 2, By::Evidence), (3, 3, By::Evidence)]);
    // A function that calls the helper is not one the helper calls: the direction counts.
    let turned = graph(&[(0x1400, 0x1408, 0x1100), (0x1300, 0x1308, 0x1200)]);
    let mut found = pair(&old, &new);
    calls::extend(&mut found, (&old, &new), (&before, &turned));
    assert!(found.matched.iter().all(|p| p.by == By::Evidence), "{:?}", found.matched);
}

mod lines;
mod rows;
