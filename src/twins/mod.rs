/*
 * XRef — Twins: other monomorphizations of a function inside one build
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! `xref twins`: the functions of the same binary whose normalized body matches a given one.
//! One signature pass over all functions (`matching::build_sigs`), then only candidates sharing
//! a strong (rare) feature with the query are scored ([`score`]). A candidate under the threshold
//! that holds every panic location of the query is listed apart as related: a copy of a generic
//! function keeps the panic sites of its own lines, while the types inlined into it may give it
//! another shape.

mod pairing;
mod report;
mod score;
mod shape;
mod shape_arm64;
#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::io::Write;

use rayon::prelude::*;

use crate::commands::Res;
use crate::image::Image;
use crate::matching::{FnSig, Freqs, build_sigs, score_pair};
use report::{QueryInfo, Report, Twin};
use score::{Lookup, Profile};

/// Default acceptance threshold; the fixture's twins score 0.93 to 0.99, its decoys and the
/// unrelated functions picked as candidates 0.40 at most, the two shapes of its `measure` 0.65.
pub const DEFAULT_MIN_SCORE: f64 = 0.7;
/// Width of the band under the threshold whose rejections are counted.
const NEAR_WINDOW: f64 = 0.15;
/// A feature shared by more functions than this is not strong enough to pick candidates.
const MAX_FEATURE_FREQ: usize = 64;
/// Queries with fewer instructions than this have too little evidence.
const MIN_INSTRUCTIONS: usize = 12;
/// Score from which a twin with shared locations or strings is `high`.
const HIGH_SCORE: f64 = 0.85;
/// Why a related row is listed although its score is under the threshold.
const RELATED_REASON: &str = "every panic location of the query, another shape";

pub struct TwinsOptions {
    pub top: usize,
    pub min_score: f64,
    pub json: bool,
}

/// `--top`: at least one row.
pub fn parse_top(text: &str) -> Result<usize, String> {
    match text.parse::<usize>() {
        Ok(n) if n >= 1 => Ok(n),
        _ => Err(format!("`{text}` is not a whole number of at least 1")),
    }
}

/// `--min-score`: a number in the range 0 to 1 (rejects NaN and infinities).
pub fn parse_min_score(text: &str) -> Result<f64, String> {
    match text.parse::<f64>() {
        Ok(v) if (0.0..=1.0).contains(&v) => Ok(v),
        _ => Err(format!("`{text}` is not a number in the range 0 to 1")),
    }
}

pub fn run(image: &Image, spec: &str, options: &TwinsOptions, out: &mut dyn Write) -> Res {
    let range = crate::graph::resolve(image, spec)?;
    let (sigs, graph) = build_sigs(image);
    let report = analyze(image, &sigs, &graph, range.start, options)?;
    if options.json { report::write_json(&report, out) } else { report::write_text(&report, out) }
}

/// The starts of the twins of the function at `start`, with the default threshold, from
/// signatures built once by the caller. Empty when the function has too little evidence.
pub fn twins_of(image: &Image, sigs: &[FnSig], graph: &crate::graph::CallGraph, start: u64) -> Vec<u64> {
    let options = TwinsOptions { top: 20, min_score: DEFAULT_MIN_SCORE, json: false };
    analyze(image, sigs, graph, start, &options).map(|r| r.twins.iter().map(|t| t.start).collect()).unwrap_or_default()
}

/// A panic location: source file and line.
type Site = (String, u32);

/// The panic locations of `q` that no more than [`MAX_FEATURE_FREQ`] functions hold, counted in
/// one pass over the functions (a signature lists each of its locations once).
fn strong_locations<'a>(q: &'a FnSig, sigs: &[FnSig]) -> Vec<&'a Site> {
    let index: HashMap<&Site, usize> = q.locs.iter().enumerate().map(|(i, l)| (l, i)).collect();
    let none = || vec![0usize; q.locs.len()];
    let holders = sigs
        .par_iter()
        .fold(none, |mut held, s| {
            for i in s.locs.iter().filter_map(|l| index.get(l)) {
                held[*i] += 1;
            }
            held
        })
        .reduce(none, |mut a, b| {
            a.iter_mut().zip(b).for_each(|(x, y)| *x += y);
            a
        });
    q.locs.iter().zip(holders).filter(|&(_, n)| n <= MAX_FEATURE_FREQ).map(|(l, _)| l).collect()
}

/// Whether a function with the panic locations `theirs` holds every one of `ours`.
fn holds_every(ours: &[Site], theirs: &[Site]) -> bool {
    !ours.is_empty() && ours.iter().all(|l| theirs.contains(l))
}

/// Indices of the functions sharing a strong feature with `q` (one of `strong_locs`, a string, an
/// immediate or a callee no more than [`MAX_FEATURE_FREQ`] functions have, or the same code hash).
fn candidates(
    q: &FnSig,
    sigs: &[FnSig],
    freqs: &Freqs,
    graph: &crate::graph::CallGraph,
    strong_locs: &[&Site],
) -> Vec<usize> {
    let rare = |n: Option<&usize>| n.is_some_and(|&n| n <= MAX_FEATURE_FREQ);
    let strong_strings: Vec<u64> = q.strings.iter().copied().filter(|h| rare(freqs.str_h.get(h))).collect();
    let strong_imms: Vec<u64> = q.imms.iter().copied().filter(|v| rare(freqs.imm.get(v))).collect();
    let strong_callees: Vec<u64> = q
        .callees
        .iter()
        .copied()
        .filter(|c| graph.callers.get(c).is_some_and(|v| distinct_callers(v) <= MAX_FEATURE_FREQ))
        .collect();
    sigs.par_iter()
        .enumerate()
        .filter(|(_, s)| s.range.start != q.range.start)
        .filter(|(_, s)| {
            (q.code_hash != 0 && s.code_hash == q.code_hash)
                || strong_locs.iter().any(|l| s.locs.contains(l))
                || strong_strings.iter().any(|h| s.strings.contains(h))
                || strong_imms.iter().any(|v| s.imms.contains(v))
                || strong_callees.iter().any(|c| s.callees.contains(c))
        })
        .map(|(i, _)| i)
        .collect()
}

/// Functions calling through `sites` (`(call site, calling function)` pairs), each counted once.
fn distinct_callers(sites: &[(u64, u64)]) -> usize {
    sites.iter().map(|&(_, from)| from).collect::<std::collections::HashSet<_>>().len()
}

/// Why a function has too little evidence to be asked about, or to be listed for another query.
fn too_little(q: &Profile) -> Option<String> {
    let s = q.sig;
    if q.shape.instructions < MIN_INSTRUCTIONS {
        return Some(format!("{} instructions (fewer than {MIN_INSTRUCTIONS})", q.shape.instructions));
    }
    let data = s.locs.len() + s.strings.len() + s.imms.len() + s.callees.len();
    (data == 0 && q.shape.blocks < 2).then(|| "one block and no locations, strings, immediates or callees".to_owned())
}

/// Confidence of one twin row.
fn twin_confidence(q: &FnSig, c: &FnSig, score: f64) -> (&'static str, Option<String>) {
    let shared = q.locs.iter().any(|l| c.locs.contains(l)) || q.strings.iter().any(|h| c.strings.contains(h));
    match (shared, score >= HIGH_SCORE) {
        (true, true) => ("high", None),
        (true, false) => ("medium", Some(format!("score under {HIGH_SCORE:.2}"))),
        (false, _) => ("low", Some("no shared panic location or string; structural evidence only".to_owned())),
    }
}

fn analyze(
    image: &Image,
    sigs: &[FnSig],
    graph: &crate::graph::CallGraph,
    start: u64,
    options: &TwinsOptions,
) -> Result<Report, Box<dyn std::error::Error>> {
    let by_start: HashMap<u64, usize> = sigs.iter().enumerate().map(|(i, s)| (s.range.start, i)).collect();
    let qi = *by_start.get(&start).ok_or_else(|| format!("no analyzed function starts at {start:#x}"))?;
    let q = Profile::new(image, &sigs[qi]);
    let info = QueryInfo {
        start: q.sig.range.start,
        end: q.sig.range.end,
        instructions: q.shape.instructions,
        blocks: q.shape.blocks,
        edges: q.shape.edges,
        locations: q.sig.locs.len(),
        strings: q.sig.strings.len(),
        immediates: q.sig.imms.len(),
        callees: q.sig.callees.len(),
    };
    let mut report = Report {
        schema_version: 1,
        query: info,
        verdict: "too little evidence",
        confidence: "low",
        confidence_reason: None,
        min_score: options.min_score,
        candidates_scored: 0,
        rejected_near_threshold: 0,
        near_window: NEAR_WINDOW,
        twins: Vec::new(),
        related: Vec::new(),
    };
    if let Some(reason) = too_little(&q) {
        report.confidence_reason = Some(reason);
        return Ok(report);
    }
    let freqs = Freqs::from_sigs(sigs);
    let look = Lookup::new(image, sigs, &by_start);
    let strong = strong_locations(q.sig, sigs);
    let picked = candidates(q.sig, sigs, &freqs, graph, &strong);
    let mut scored: Vec<Twin> = picked
        .par_iter()
        .filter_map(|&i| {
            let c = Profile::new(image, &sigs[i]);
            // A function that could not be asked about is not an answer either.
            if too_little(&c).is_some() {
                return None;
            }
            let s = score::score(&q, &c, &look);
            let (confidence, confidence_reason) = twin_confidence(q.sig, c.sig, s.score);
            Some(Twin {
                start: c.sig.range.start,
                end: c.sig.range.end,
                score: s.score,
                confidence,
                confidence_reason,
                parts: s.parts,
                block_delta: s.block_delta,
                callees: s.callees,
                immediates: s.immediates,
                displacements: s.displacements,
                match_score: 0,
            })
        })
        .collect();
    scored.sort_by(|a, b| b.score.total_cmp(&a.score).then(a.start.cmp(&b.start)));
    report.candidates_scored = scored.len();
    report.rejected_near_threshold =
        scored.iter().filter(|t| t.score < options.min_score && t.score >= options.min_score - NEAR_WINDOW).count();
    let (mut scored, under): (Vec<Twin>, Vec<Twin>) = scored.into_iter().partition(|t| t.score >= options.min_score);
    scored.truncate(options.top);
    // Related needs one rare panic location: lines many functions share say nothing about one.
    let same_lines = |t: &Twin| by_start.get(&t.start).is_some_and(|&i| holds_every(&q.sig.locs, &sigs[i].locs));
    if !strong.is_empty() {
        report.related = under.into_iter().filter(same_lines).take(options.top).collect();
    }
    for t in &mut report.related {
        (t.confidence, t.confidence_reason) = ("medium", Some(RELATED_REASON.to_owned()));
    }
    // The cross-build score is there for reference and ranks nothing, so only listed rows pay for it.
    for t in scored.iter_mut().chain(&mut report.related) {
        if let Some(&i) = by_start.get(&t.start) {
            t.match_score = score_pair(q.sig, &sigs[i], &freqs).0;
        }
    }
    let has_data = !q.sig.locs.is_empty() || !q.sig.strings.is_empty();
    (report.confidence, report.confidence_reason) = if has_data {
        ("high", None)
    } else {
        (
            "medium",
            Some(
                "the query has no panic location or string; candidates are picked by immediates, callees or code hash"
                    .to_owned(),
            ),
        )
    };
    if picked.is_empty() {
        report.confidence = "low";
        report.confidence_reason = Some("no function shares a rare feature with the query".to_owned());
    }
    report.verdict = if scored.is_empty() { "no twins" } else { "twins" };
    report.twins = scored;
    Ok(report)
}
