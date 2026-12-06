/*
 * XRef — `changes`: rows of the constants, immediates, control flow, new and removed functions sections
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Every pair whose code differs lands in at most one of `constants` (same counts, other
//! constants), `control flow` (other block or instruction count) and `immediates` (same shape,
//! other immediates of any size); a pair with none of them is only counted. Unpaired functions
//! with a panic location or a string are listed ([`super::unpaired`]), the rest counted.

use std::cmp::Ordering;
use std::collections::HashMap;
use std::ops::Range;

use rayon::prelude::*;
use serde::Serialize;

use super::pairing::{Pair, Pairing};
use super::shape::{Difference, Shape};
use super::unpaired::{FunctionRow, unpaired};
use crate::image::Image;
use crate::matching::FnSig;

/// A function's address range, in hex.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Span {
    pub start: String,
    pub end: String,
}

impl Span {
    pub fn of(range: &Range<u64>) -> Self {
        Self { start: format!("{:#x}", range.start), end: format!("{:#x}", range.end) }
    }
}

/// One paired function: its ranges in both builds and the pairing evidence.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Paired {
    pub old: Span,
    pub new: Span,
    /// What paired the two, in the words of [`super::pairing::By`]. `paired_by` in the JSON.
    #[serde(rename = "paired_by")]
    pub by: &'static str,
    pub score: u64,
    pub low_score: bool,
    /// The first source location of the OLD function, when it has one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub location: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ConstantRow {
    #[serde(flatten)]
    pub pair: Paired,
    pub constants_gone: Vec<u64>,
    pub constants_new: Vec<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct FlowRow {
    #[serde(flatten)]
    pub pair: Paired,
    pub old_blocks: usize,
    pub new_blocks: usize,
    pub old_instructions: usize,
    pub new_instructions: usize,
    pub block_delta: i64,
    pub instruction_delta: i64,
    pub constants_gone: Vec<u64>,
    pub constants_new: Vec<u64>,
}

/// The function rows of one report.
#[derive(Debug, Default)]
pub struct Functions {
    pub constants: Vec<ConstantRow>,
    pub flow: Vec<FlowRow>,
    /// Pairs with the same shape whose immediates differ; also counted in `same_shape`.
    pub immediates: Vec<ConstantRow>,
    /// Paired by evidence with the same counts and constants.
    pub same_shape: usize,
    pub added: Vec<FunctionRow>,
    pub removed: Vec<FunctionRow>,
    /// Unpaired functions without a panic location or a string, NEW then OLD.
    pub bare: (usize, usize),
}

/// The source location a function is shown with: its first one in the program's own source (see
/// [`own`]), or else its first one outside the standard library, or else its first one. Code of
/// a dependency inlined ahead of the function's own panic site does not make it a dependency's.
pub fn location(sig: &FnSig) -> Option<String> {
    let first = |fits: fn(&str) -> bool| sig.locs.iter().find(|(file, _)| fits(file));
    let found = first(|file| !absolute(file))
        .or_else(|| first(|file| !file.starts_with("/rustc/")))
        .or_else(|| sig.locs.first());
    found.map(|(file, line)| format!("{file}:{line}"))
}

fn signed(n: usize) -> i64 {
    i64::try_from(n).unwrap_or(i64::MAX)
}

/// A paired function in one of the two sections.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Changed {
    Constants(ConstantRow),
    ControlFlow(FlowRow),
    /// Same shape, other immediates: the row lists every immediate that differs.
    Immediates(ConstantRow),
}

/// The row of one pair from its two shapes; `None` when the shapes do not differ.
pub fn row(pair: Paired, old: &Shape, new: &Shape) -> Option<Changed> {
    let (gone, added) = (old.without(new), new.without(old));
    match old.difference(new) {
        Difference::None if old.immediates == new.immediates => None,
        Difference::None => Some(Changed::Immediates(ConstantRow {
            pair,
            constants_gone: old.immediates_without(new),
            constants_new: new.immediates_without(old),
        })),
        Difference::Constants => {
            Some(Changed::Constants(ConstantRow { pair, constants_gone: gone, constants_new: added }))
        }
        Difference::ControlFlow => Some(Changed::ControlFlow(FlowRow {
            pair,
            old_blocks: old.blocks,
            new_blocks: new.blocks,
            old_instructions: old.instructions,
            new_instructions: new.instructions,
            block_delta: signed(new.blocks) - signed(old.blocks),
            instruction_delta: signed(new.instructions) - signed(old.instructions),
            constants_gone: gone,
            constants_new: added,
        })),
    }
}

/// Whether a location is in the workspace the binary was built from: cargo names those files by
/// a relative path, and the files of a dependency or of the standard library by an absolute one.
pub fn own(location: Option<&String>) -> bool {
    location.is_some_and(|l| !absolute(l))
}

/// Whether `path` is absolute on the machine that built the binary: `/…`, or on Windows `C:\…`,
/// `C:/…` and `\\…`.
pub fn absolute(path: &str) -> bool {
    let drive = matches!(path.as_bytes(), [letter, b':', b'\\' | b'/', ..] if letter.is_ascii_alphabetic());
    drive || path.starts_with(['/', '\\'])
}

/// `a` before `b` when only `a` is located in the program's own source.
pub fn own_first(a: Option<&String>, b: Option<&String>) -> Ordering {
    own(b).cmp(&own(a))
}

/// The program's own source first. Then the row with a constant that changed in the fewest
/// functions, those of `flow` counted too: a struct that grew moves one offset in every function
/// reading it, a limit changes in one. Then fewest changed constants, then by OLD address.
pub fn rank_constants(rows: &mut [ConstantRow], flow: &[FlowRow]) {
    let changed =
        |row: &ConstantRow| row.constants_gone.iter().chain(&row.constants_new).copied().collect::<Vec<u64>>();
    let elsewhere = flow.iter().flat_map(|row| row.constants_gone.iter().chain(&row.constants_new).copied());
    let mut held: HashMap<u64, usize> = HashMap::new();
    for constant in rows.iter().flat_map(changed).chain(elsewhere) {
        *held.entry(constant).or_default() += 1;
    }
    rows.sort_by_cached_key(|row| {
        let constants = changed(row);
        let rarest = constants.iter().filter_map(|constant| held.get(constant)).min().copied().unwrap_or(usize::MAX);
        let start = row.pair.old.start.clone();
        (!own(row.pair.location.as_ref()), rarest, constants.len(), start.len(), start)
    });
}

/// `|instruction delta| / old instructions` of `a` against `b`, exactly.
fn relative(a: &FlowRow, b: &FlowRow) -> Ordering {
    let weight = |r: &FlowRow, other: &FlowRow| {
        u128::from(r.instruction_delta.unsigned_abs()) * u128::try_from(other.old_instructions.max(1)).unwrap_or(1)
    };
    weight(a, b).cmp(&weight(b, a))
}

/// The program's own source first, then the largest change: the instruction delta relative to
/// the function's old size, then the block delta, then by OLD address.
pub fn rank_flow(rows: &mut [FlowRow]) {
    rows.sort_by(|a, b| {
        own_first(a.pair.location.as_ref(), b.pair.location.as_ref())
            .then_with(|| relative(b, a))
            .then_with(|| b.block_delta.unsigned_abs().cmp(&a.block_delta.unsigned_abs()))
            .then_with(|| a.pair.old.start.len().cmp(&b.pair.old.start.len()))
            .then_with(|| a.pair.old.start.cmp(&b.pair.old.start))
    });
}

pub fn classify(images: (&Image, &Image), old: &[FnSig], new: &[FnSig], pairing: &Pairing) -> Functions {
    let compared: Vec<Option<Changed>> = pairing
        .matched
        .par_iter()
        .map(|p: &Pair| {
            let (o, n) = (&old[p.old], &new[p.new]);
            let paired = Paired {
                old: Span::of(&o.range),
                new: Span::of(&n.range),
                by: p.by.words(),
                score: p.score,
                low_score: p.low,
                location: location(o),
            };
            row(paired, &Shape::of(images.0, &o.range), &Shape::of(images.1, &n.range))
        })
        .collect();
    let mut out = Functions::default();
    for found in compared {
        match found {
            None => out.same_shape += 1,
            Some(Changed::Constants(constant)) => out.constants.push(constant),
            Some(Changed::ControlFlow(flow)) => out.flow.push(flow),
            Some(Changed::Immediates(immediate)) => {
                out.same_shape += 1;
                out.immediates.push(immediate);
            }
        }
    }
    rank_constants(&mut out.constants, &out.flow);
    rank_constants(&mut out.immediates, &out.flow);
    rank_flow(&mut out.flow);
    let (closest_old, closest_new) = pairing.closest(old.len(), new.len());
    let (added, bare_new) = unpaired(new, &pairing.added, &closest_new);
    let (removed, bare_old) = unpaired(old, &pairing.removed, &closest_old);
    (out.added, out.removed, out.bare) = (added, removed, (bare_new, bare_old));
    out
}
