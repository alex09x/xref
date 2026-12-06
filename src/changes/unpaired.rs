/*
 * XRef — `changes`: the functions in one build only, the least like any of the other build first
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A function in one build only is listed when it has a panic location or a string. Many of
//! them are functions of both builds that pass 2 could not tell from their siblings, so each
//! row carries the best score the function reached against a function the other build has left
//! unpaired. The lower it is, the less the other build has anything like it: those come first,
//! after the rule every function section has, the program's own source before the rest.

use serde::Serialize;

use super::functions::{Span, location, own_first};
use crate::matching::FnSig;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct FunctionRow {
    pub range: Span,
    pub size: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub location: Option<String>,
    pub strings: usize,
    /// The best score pass 2 gave it against a function of the other build that is still
    /// unpaired; 0 when it scored against none of them. A location or a string that too many
    /// functions have proposes no candidate, so 0 does not say that nothing is shared.
    pub closest_score: u64,
}

/// The program's own source first, then the lowest closest score, then the larger function,
/// then by address.
pub fn rank(rows: &mut [FunctionRow]) {
    rows.sort_by(|a, b| {
        own_first(a.location.as_ref(), b.location.as_ref())
            .then_with(|| a.closest_score.cmp(&b.closest_score))
            .then_with(|| b.size.cmp(&a.size))
            .then_with(|| a.range.start.len().cmp(&b.range.start.len()))
            .then_with(|| a.range.start.cmp(&b.range.start))
    });
}

/// The functions `which` of `sigs` that have a panic location or a string, ranked, and how many
/// have neither. `closest` holds the closest score of every function of `sigs`.
pub fn unpaired(sigs: &[FnSig], which: &[usize], closest: &[u64]) -> (Vec<FunctionRow>, usize) {
    let mut rows: Vec<FunctionRow> = which
        .iter()
        .map(|&at| (&sigs[at], closest[at]))
        .filter(|(sig, _)| !sig.locs.is_empty() || !sig.strings.is_empty())
        .map(|(sig, closest_score)| FunctionRow {
            range: Span::of(&sig.range),
            size: sig.range.end - sig.range.start,
            location: location(sig),
            strings: sig.strings.len(),
            closest_score,
        })
        .collect();
    rank(&mut rows);
    let bare = which.len() - rows.len();
    (rows, bare)
}
