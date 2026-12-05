/*
 * XRef — route: the jump tables that dispatch over an enum, with their confidence
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Nothing in a stripped binary names the enum a `match` is over. A table is tied to an enum by
//! the tag it is dispatched on, when that tag is read the way a writer of the enum reads its own
//! (`index = tag - bias`, with the variant that holds the payload). One type has one encoding, so
//! a table whose tag is read another way is over another type and is left out. A tag that is the
//! plain index says less: every enum without a niche reads the same. A table whose tag load was
//! not found is tied by its number of arms alone. What each arm calls on its own comes from
//! [`dispatches`], by control-flow reach.

use std::cmp::Reverse;
use std::collections::BTreeSet;
use std::ops::Range;

use rayon::prelude::*;

use super::enums::Enum;
use crate::image::Image;
use crate::origin::dispatch::{Tag, tag_of};
use crate::schema::dispatch::{Dispatch, dispatches};
use crate::tables::tables;

/// A table whose arm count differs more from the enum's variant count is not traced.
const ARM_SLACK: usize = 2;
/// Handlers listed per table.
pub const MAX_HANDLERS: usize = 8;

/// What ties a table to an enum, strongest first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Tie {
    /// Its tag has the encoding a writer of the enum reads, and that encoding is the enum's own:
    /// a bias, or a variant that holds the payload.
    NicheTag,
    /// Its tag and a writer's are both the plain index.
    PlainTag,
    /// No tag to compare: it has as many arms as the enum has variants.
    ArmCount,
}

impl Tie {
    pub const fn words(self) -> &'static str {
        match self {
            Self::NicheTag => "niche tag",
            Self::PlainTag => "plain tag",
            Self::ArmCount => "arm count",
        }
    }
}

/// A table over an enum whose arm for the name calls something of its own.
pub struct Listed {
    pub enum_at: usize,
    pub function: u64,
    pub table: u64,
    pub tie: Tie,
    pub distinct: usize,
    pub confidence: &'static str,
    pub reason: Option<String>,
    pub handlers: Vec<u64>,
}

/// Both tags are read the same way: the same bias and the same variant holding the payload. The
/// bias is compared in the bytes both loads have.
fn same_encoding(a: &Tag, b: &Tag) -> bool {
    let mask = a.mask() & b.mask();
    a.bias & mask == b.bias & mask && a.dataful == b.dataful
}

/// What ties a table of `arms` arms dispatched on `here` to `of`. With a tag on both sides the
/// encodings decide, and the table's index is then the variant's. Without one, the arm count does.
pub fn tie(of: &Enum, arms: usize, here: Option<&Tag>) -> Option<Tie> {
    let mut theirs = of.writers.iter().filter_map(|writer| writer.tag.as_ref()).peekable();
    match here {
        Some(here) if theirs.peek().is_some() => theirs
            .any(|there| same_encoding(here, there))
            .then(|| if here.bias != 0 || here.dataful.is_some() { Tie::NicheTag } else { Tie::PlainTag }),
        _ => (arms == of.variants).then_some(Tie::ArmCount),
    }
}

/// The confidence tier of a table and why it is not `high`.
pub fn confidence(tie: Tie, distinct: usize, variants: usize) -> (&'static str, Option<String>) {
    if distinct * 2 < variants {
        let few = format!(
            "only {distinct} of {variants} variants have a handler of their own; a Drop, Clone or PartialEq has few"
        );
        return ("low", Some(few));
    }
    match tie {
        Tie::NicheTag => ("high", None),
        Tie::PlainTag => {
            ("medium", Some("the tag is the plain index, as in every enum with as many variants".to_owned()))
        }
        Tie::ArmCount => ("medium", Some("no tag load to compare: tied by the number of arms".to_owned())),
    }
}

const fn rank(confidence: &str) -> u8 {
    match confidence.as_bytes() {
        b"high" => 0,
        b"medium" => 1,
        _ => 2,
    }
}

fn listed(enum_at: usize, of: &Enum, function: u64, dispatch: &Dispatch, tie: Tie) -> Option<Listed> {
    // An index past the last variant fills the table out: what it jumps to is taken from no variant.
    let own = dispatch.calls_within(of.variants);
    let handlers = own.get(of.index).filter(|called| !called.is_empty())?;
    let distinct = dispatch.distinct_within(of.variants);
    let (confidence, reason) = confidence(tie, distinct, of.variants);
    Some(Listed {
        enum_at,
        function,
        table: dispatch.table,
        tie,
        distinct,
        confidence,
        reason,
        handlers: handlers.iter().copied().take(MAX_HANDLERS).collect(),
    })
}

/// The tables of `function` over one of `enums`.
fn over(image: &Image, enums: &[Enum], function: &Range<u64>) -> Vec<Listed> {
    let mut out = Vec::new();
    let mut dispatched: Option<Vec<Dispatch>> = None;
    // A table two jumps of the function go through is one table.
    let mut seen: BTreeSet<u64> = BTreeSet::new();
    for table in tables(image, function) {
        if !seen.insert(table.base) {
            continue;
        }
        let arms = table.arms.len();
        let near: Vec<usize> = (0..enums.len()).filter(|&e| arms.abs_diff(enums[e].variants) <= ARM_SLACK).collect();
        if near.is_empty() {
            continue;
        }
        let here = tag_of(image, function, table.dispatch);
        for at in near {
            let Some(tie) = tie(&enums[at], arms, here.as_ref()) else { continue };
            // Only the tables that can be over one of the enums are traced.
            let traced = |arms: usize| enums.iter().any(|of| arms.abs_diff(of.variants) <= ARM_SLACK);
            let found = dispatched.get_or_insert_with(|| dispatches(image, function.start, traced));
            let Some(dispatch) = found.iter().find(|d| d.table == table.base) else { continue };
            out.extend(listed(at, &enums[at], function.start, dispatch, tie));
        }
    }
    out
}

/// One parallel pass over every function but `skip`: the tables over `enums` whose arm for the
/// name has a call of its own, best first.
pub fn scan(image: &Image, enums: &[Enum], skip: &BTreeSet<u64>) -> Vec<Listed> {
    let mut found: Vec<Listed> = image
        .functions
        .par_iter()
        .filter(|function| !skip.contains(&function.start))
        .flat_map_iter(|function| over(image, enums, function))
        .collect();
    found.sort_by_key(|l| (l.enum_at, rank(l.confidence), l.tie, Reverse(l.distinct), l.function, l.table));
    found
}
