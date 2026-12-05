/*
 * XRef — `changes`: the serde and errors sections, composed from `schema` and `errors`
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! `serde` is `schema --diff` over every type of both builds. `errors` is `errors --diff` over
//! every table of OLD with at least [`MIN_ROWS`] rows naming a template, at least half of its
//! rows, paired with the NEW table sharing the most templates (at least half of them).

use std::cmp::Reverse;
use std::collections::{BTreeSet, HashMap};

use rayon::prelude::*;
use serde::Serialize;

use super::functions::Span;
use crate::errors_table::diff::{Diff, compare};
use crate::errors_table::locate::shared;
use crate::errors_table::rows::all_in;
use crate::errors_table::{Enum, Row};
use crate::image::Image;
use crate::schema::catalog::Catalog;
use crate::schema::diff::{Change, diff};
use crate::schema::model::Type;

/// Rows naming a message an OLD table needs to be read as an error enum.
pub const MIN_ROWS: usize = 8;

/// The `schema --diff` changes between all serde types of both builds, or why there are none to
/// read.
pub fn serde(old: &Image, new: &Image) -> (Vec<Change>, Option<String>) {
    let (mine, theirs) = (Catalog::new(old), Catalog::new(new));
    if mine.types.is_empty() && theirs.types.is_empty() {
        return (Vec::new(), Some("no serde visitor of a struct or an enum was found in either build".to_owned()));
    }
    let this: Vec<&Type> = mine.types.iter().collect();
    let other: Vec<&Type> = theirs.types.iter().collect();
    (diff(&this, &other), None)
}

/// One difference between the two builds of an error enum.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ErrorRow {
    pub old_function: Span,
    pub new_function: Span,
    /// `shifted`, `new`, `removed` or `reworded`.
    pub change: &'static str,
    /// The OLD index or inclusive index range (`6..=13`); absent for a new message.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub old_index: Option<String>,
    /// The NEW index or inclusive index range; absent for a removed message.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub new_index: Option<String>,
    /// How many indices a shifted range moved.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub delta: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub old_template: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub new_template: Option<String>,
}

fn texted(e: &Enum) -> usize {
    e.rows.iter().filter(|r| r.template.is_some()).count()
}

/// Every table of `image` read as an enum with at least `min` rows naming a template; with
/// `mostly`, only those where at least half of the rows name one (what `errors` lists with a
/// confidence of `high` or `medium`).
fn tables(image: &Image, min: usize, mostly: bool) -> Vec<Enum> {
    image
        .functions
        .par_iter()
        .flat_map_iter(|f| all_in(image, f))
        .filter(|e| texted(e) >= min && (!mostly || texted(e) * 2 >= e.rows.len()))
        .collect()
}

fn templates(e: &Enum) -> impl Iterator<Item = &str> {
    e.rows.iter().filter_map(|r| r.template.as_deref())
}

/// Template -> the tables of `pool` that have it.
fn by_template(pool: &[Enum]) -> HashMap<&str, Vec<usize>> {
    let mut found: HashMap<&str, Vec<usize>> = HashMap::new();
    for (at, e) in pool.iter().enumerate() {
        for template in templates(e) {
            let list = found.entry(template).or_default();
            if list.last() != Some(&at) {
                list.push(at);
            }
        }
    }
    found
}

/// What became of one OLD table.
enum Outcome<'a> {
    /// No NEW table shares at least half of its messages.
    Unshared,
    /// Several NEW tables share as many, and they differ from it in different ways.
    Tied,
    /// The NEW table sharing the most messages, and how the two differ.
    Compared(&'a Enum, Diff),
}

/// `this` against the tables of `pool` sharing the most templates with it. Several that share as
/// many are copies of one enum when each differs from `this` the same way: the first stands for
/// them.
fn outcome<'a>(this: &Enum, pool: &'a [Enum], index: &HashMap<&str, Vec<usize>>) -> Outcome<'a> {
    let near: BTreeSet<usize> = templates(this).filter_map(|t| index.get(t)).flatten().copied().collect();
    let scored: Vec<(usize, &Enum)> = near.into_iter().map(|at| (shared(this, &pool[at]), &pool[at])).collect();
    let best = scored.iter().map(|(n, _)| *n).max().unwrap_or(0);
    if best == 0 || best * 2 < texted(this) {
        return Outcome::Unshared;
    }
    let mut top = scored.iter().filter(|(n, _)| *n == best).map(|(_, e)| *e);
    let Some(first) = top.next() else { return Outcome::Unshared };
    let mut d = compare(&this.rows, &first.rows);
    for other in top {
        let theirs = compare(&this.rows, &other.rows);
        if !same_rows(&theirs, &d) {
            return Outcome::Tied;
        }
        // The copies list the same rows, and one may read fewer of its rows than another: what
        // the least read of them leaves open stays open.
        d.ambiguous = d.ambiguous.max(theirs.ambiguous);
        d.untexted = (d.untexted.0.max(theirs.untexted.0), d.untexted.1.max(theirs.untexted.1));
    }
    Outcome::Compared(first, d)
}

/// Whether two comparisons list the same rows: the parts of a [`Diff`] that [`rows`] reads. How
/// many rows without a message each table has is not one of them.
fn same_rows(a: &Diff, b: &Diff) -> bool {
    a.shifted == b.shifted && a.only_this == b.only_this && a.only_other == b.only_other && a.changed == b.changed
}

const fn is_empty(d: &Diff) -> bool {
    d.shifted.is_empty() && d.only_this.is_empty() && d.only_other.is_empty() && d.changed.is_empty()
}

fn range(from: usize, to: usize) -> String {
    if from == to { from.to_string() } else { format!("{from}..={to}") }
}

/// The rows of one compared pair: shifts, new, removed and reworded messages, in that order.
pub fn rows(old: &Enum, new: &Enum, d: &Diff) -> Vec<ErrorRow> {
    let base = |change| ErrorRow {
        old_function: Span::of(&old.function),
        new_function: Span::of(&new.function),
        change,
        old_index: None,
        new_index: None,
        delta: None,
        old_template: None,
        new_template: None,
    };
    let text = |r: &Row| r.template.clone();
    let mut out = Vec::new();
    for run in &d.shifted {
        let other = run.other();
        out.push(ErrorRow {
            old_index: Some(range(*run.this.start(), *run.this.end())),
            new_index: Some(range(*other.start(), *other.end())),
            delta: Some(run.delta),
            ..base("shifted")
        });
    }
    for r in &d.only_other {
        out.push(ErrorRow { new_index: Some(r.index.to_string()), new_template: text(r), ..base("new") });
    }
    for r in &d.only_this {
        out.push(ErrorRow { old_index: Some(r.index.to_string()), old_template: text(r), ..base("removed") });
    }
    for c in &d.changed {
        out.push(ErrorRow {
            old_index: Some(c.this.index.to_string()),
            new_index: Some(c.other.index.to_string()),
            old_template: text(&c.this),
            new_template: text(&c.other),
            ..base("reworded")
        });
    }
    out
}

/// What the comparison does not say for certain, summed over the tables compared: those with a
/// row listed, and those with none that have rows it could not read.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Unsure {
    /// Places where the two tables have a different number of messages the other lacks. Only a
    /// table with a row listed has one.
    gaps: usize,
    /// Rows that name no message that could be read, OLD then NEW.
    untexted: (usize, usize),
}

impl Unsure {
    fn of<'a>(diffs: impl Iterator<Item = &'a Diff>) -> Self {
        diffs.fold(Self::default(), |sum, d| Self {
            gaps: sum.gaps + d.ambiguous,
            untexted: (sum.untexted.0 + d.untexted.0, sum.untexted.1 + d.untexted.1),
        })
    }

    fn words(self) -> Vec<String> {
        let mut out = Vec::new();
        if self.gaps > 0 {
            out.push(format!(
                "in the tables listed, gaps where each build has a different number of unpaired messages: {} (which \
                 message was reworded cannot be told there, so they are listed as removed and new)",
                self.gaps
            ));
        }
        if self.untexted != (0, 0) {
            out.push(format!(
                "in the tables compared, rows naming no message that could be read: {} of OLD, {} of NEW (they are \
                 not compared: a message listed as removed or new may be one the other build still has in such a \
                 row, and a change in such a row is not listed)",
                self.untexted.0, self.untexted.1
            ));
        }
        out
    }
}

/// What the section leaves out, in words.
fn note(total: usize, unshared: usize, tied: usize, copies: usize, unsure: Unsure) -> Option<String> {
    let mut parts = Vec::new();
    if unshared > 0 {
        parts
            .push(format!("{unshared} have no NEW table sharing at least half of their messages and are not compared"));
    }
    if tied > 0 {
        parts.push(format!(
            "{tied} have several NEW tables sharing as many messages that differ from each other and are not compared"
        ));
    }
    if copies > 0 {
        parts.push(format!("{copies} repeat a table listed here with the same difference"));
    }
    let tables = (!parts.is_empty()).then(|| format!("of the {total} error tables of OLD: {}", parts.join("; ")));
    let said: Vec<String> = tables.into_iter().chain(unsure.words()).collect();
    (!said.is_empty()).then(|| said.join("; "))
}

/// The rows of every table of `mine` (OLD) that differs from its table of `theirs` (NEW), and
/// what was left out. A table with a shifted range comes first, because the index of an error
/// is its code on the wire, then the table with more messages. Copies of one table with one
/// difference are listed once.
pub fn compared(mine: &[Enum], theirs: &[Enum]) -> (Vec<ErrorRow>, Option<String>) {
    let index = by_template(theirs);
    let outcomes: Vec<Outcome<'_>> = mine.par_iter().map(|this| outcome(this, theirs, &index)).collect();
    let (mut unshared, mut tied, mut copies) = (0, 0, 0);
    let mut kept: Vec<(&Enum, &Enum, Diff)> = Vec::new();
    // The tables with no row to list that have rows the comparison could not read, copies of
    // one table once: nothing differs in what was read, which is not all of the table.
    let mut unread: Vec<(&Enum, Diff)> = Vec::new();
    for (this, found) in mine.iter().zip(outcomes) {
        match found {
            Outcome::Unshared => unshared += 1,
            Outcome::Tied => tied += 1,
            Outcome::Compared(_, d) if is_empty(&d) => {
                let seen = |(listed, same): &(&Enum, Diff)| listed.rows == this.rows && same.untexted == d.untexted;
                if d.untexted != (0, 0) && !unread.iter().any(seen) {
                    unread.push((this, d));
                }
            }
            Outcome::Compared(other, d) => {
                if kept.iter().any(|(listed, _, same)| listed.rows == this.rows && *same == d) {
                    copies += 1;
                } else {
                    kept.push((this, other, d));
                }
            }
        }
    }
    kept.sort_by_key(|(this, _, d)| (d.shifted.is_empty(), Reverse(texted(this)), this.function.start, this.table));
    let out = kept.iter().flat_map(|(this, other, d)| rows(this, other, d)).collect();
    let unsure = Unsure::of(kept.iter().map(|(_, _, d)| d).chain(unread.iter().map(|(_, d)| d)));
    (out, note(mine.len(), unshared, tied, copies, unsure))
}

/// The rows of every OLD error table whose NEW counterpart differs, or why there are none.
pub fn errors(old: &Image, new: &Image) -> (Vec<ErrorRow>, Option<String>) {
    let (mine, theirs) = rayon::join(|| tables(old, MIN_ROWS, true), || tables(new, 1, false));
    if mine.is_empty() {
        let note = format!(
            "no table with {MIN_ROWS} or more rows naming a message, at least half of its rows, was found in OLD"
        );
        return (Vec::new(), Some(note));
    }
    compared(&mine, &theirs)
}
