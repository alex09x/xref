/*
 * XRef — route: from a variant's wire name to the handlers its dispatchers call
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! `xref route NAME`: the chain `refs`, `variant`, `variant --names-from` and `calls` give by
//! hand. Where the name is written (a `Serialize`, `Display` or `Debug` arm) and read (a
//! `VARIANTS` array), grouped into enums; the jump tables over each enum, tied to it by the tag
//! they read or by their arm count; the calls of their own of the arm for the name; and the other
//! copies of those functions ([`crate::twins`]).

mod enums;
mod report;
mod tables;
#[cfg(test)]
mod tests;

use std::collections::{BTreeSet, HashMap, HashSet};
use std::io::Write;

use crate::commands::Res;
use crate::graph::CallGraph;
use crate::image::Image;
use crate::matching::{FnSig, build_sigs};
use enums::Enum;
use report::{ArrayRow, Callee, CopyRow, EnumRow, Handler, Report, TableRow, WriterRow, hex, tag_words};
use tables::Listed;

/// Deepest `--depth`.
const MAX_DEPTH: usize = 4;
/// A callee with more callers is a shared helper and is not listed.
const MAX_CALLERS: usize = 16;
/// Callees listed per function.
const MAX_CALLEES: usize = 8;

pub struct Options {
    pub top: usize,
    pub depth: usize,
    pub json: bool,
}

/// `--depth`: 1 to 4.
pub fn parse_depth(text: &str) -> Result<usize, String> {
    match text.parse::<usize>() {
        Ok(n) if (1..=MAX_DEPTH).contains(&n) => Ok(n),
        _ => Err(format!("`{text}` is not a whole number from 1 to {MAX_DEPTH}")),
    }
}

pub fn run(image: &Image, name: &str, options: &Options, out: &mut dyn Write) -> Res {
    let report = analyze(image, name, options);
    if options.json { report::write_json(&report, out) } else { report::write_text(&report, out) }
}

/// Signatures for the copies, built on first use.
struct Copies<'a> {
    image: &'a Image,
    built: Option<(Vec<FnSig>, CallGraph)>,
    known: HashMap<u64, Vec<u64>>,
}

impl<'a> Copies<'a> {
    fn new(image: &'a Image) -> Self {
        Self { image, built: None, known: HashMap::new() }
    }

    fn built(&mut self) -> &(Vec<FnSig>, CallGraph) {
        self.built.get_or_insert_with(|| build_sigs(self.image))
    }

    fn of(&mut self, start: u64) -> Vec<u64> {
        if let Some(known) = self.known.get(&start) {
            return known.clone();
        }
        let image = self.image;
        let (sigs, graph) = self.built();
        let found = crate::twins::twins_of(image, sigs, graph, start);
        self.known.insert(start, found.clone());
        found
    }

    /// The callees of `function` down to `left` more calls, without shared helpers. `followed`
    /// holds, for each function listed, how many calls below it were followed: one met again
    /// nearer the arm, with more calls left, is followed again.
    fn callees(&mut self, function: u64, left: usize, followed: &mut HashMap<u64, usize>) -> Vec<Callee> {
        if left == 0 {
            return Vec::new();
        }
        let graph = &self.built().1;
        let sites = graph.callees.get(&function).map_or(&[][..], Vec::as_slice);
        let distinct: BTreeSet<u64> = sites.iter().map(|(_, to)| *to).collect();
        let caller_count =
            |to: u64| graph.callers.get(&to).map_or(0, |v| v.iter().map(|(_, f)| *f).collect::<HashSet<_>>().len());
        // Collected so that the borrow of the graph ends before the recursion.
        #[allow(clippy::needless_collect)]
        let kept: Vec<u64> = distinct
            .into_iter()
            .filter(|to| *to != function && caller_count(*to) <= MAX_CALLERS)
            .take(MAX_CALLEES)
            .collect();
        kept.into_iter()
            .map(|to| {
                let below = if followed.get(&to).is_none_or(|had| *had < left - 1) {
                    followed.insert(to, left - 1);
                    self.callees(to, left - 1, followed)
                } else {
                    Vec::new()
                };
                Callee { address: hex(to), copies: self.of(to).into_iter().map(hex).collect(), callees: below }
            })
            .collect()
    }
}

fn enum_row(found: &Enum) -> EnumRow {
    EnumRow {
        label: found.label.clone(),
        variants: found.variants,
        index: found.index,
        writers: found
            .writers
            .iter()
            .map(|w| WriterRow {
                function: hex(w.function),
                table: hex(w.table),
                arm: w.index,
                tag: tag_words(w.tag.as_ref()),
            })
            .collect(),
        arrays: found
            .readers
            .iter()
            .map(|r| ArrayRow {
                address: hex(r.address),
                position: r.position,
                functions: r.functions.iter().copied().map(hex).collect(),
            })
            .collect(),
        tables: Vec::new(),
        tables_not_listed: 0,
    }
}

fn copy_row(listed: &Listed) -> CopyRow {
    CopyRow {
        function: hex(listed.function),
        table: hex(listed.table),
        handlers: listed.handlers.iter().copied().map(hex).collect(),
    }
}

fn table_row(listed: &Listed, copies: &mut Copies<'_>, depth: usize) -> TableRow {
    let handlers = listed
        .handlers
        .iter()
        .map(|&handler| {
            // The dispatcher and the handler themselves are never followed again.
            let mut followed = HashMap::from([(listed.function, usize::MAX), (handler, usize::MAX)]);
            Handler {
                address: hex(handler),
                copies: copies.of(handler).into_iter().map(hex).collect(),
                callees: copies.callees(handler, depth - 1, &mut followed),
            }
        })
        .collect();
    TableRow {
        function: hex(listed.function),
        table: hex(listed.table),
        tied_by: listed.tie.words(),
        confidence: listed.confidence,
        confidence_reason: listed.reason.clone(),
        distinct_handlers: listed.distinct,
        handlers,
        copies: Vec::new(),
    }
}

/// The rows of one enum's tables, best first. A table in a copy of a function already listed goes
/// under that row, whatever `top` is; of the others, `top` are listed and the rest counted.
fn table_rows(rows: &[&Listed], copies: &mut Copies<'_>, options: &Options) -> (Vec<TableRow>, usize) {
    let mut kept: Vec<TableRow> = Vec::new();
    // The functions of the rows kept, each with its copies.
    let mut families: Vec<(u64, Vec<u64>)> = Vec::new();
    let mut not_listed = 0;
    for listed in rows {
        let family = families
            .iter()
            .position(|(function, twins)| *function != listed.function && twins.contains(&listed.function));
        if let Some(at) = family {
            kept[at].copies.push(copy_row(listed));
        } else if kept.len() < options.top {
            families.push((listed.function, copies.of(listed.function)));
            kept.push(table_row(listed, copies, options.depth));
        } else {
            not_listed += 1;
        }
    }
    (kept, not_listed)
}

fn analyze(image: &Image, name: &str, options: &Options) -> Report {
    let (string_references, referring) = enums::references(image, name);
    let index = crate::schema::index::Index::new(image);
    let arrays = crate::schema::enums::Enums::new(&index).arrays;
    let readers = enums::readers(&arrays, name);
    let passing: BTreeSet<u64> = arrays.iter().flat_map(|a| a.functions.iter().copied()).collect();
    let writers = enums::writers(image, &referring, name, &passing);
    let mut report = Report {
        schema_version: 1,
        name: name.to_owned(),
        string_references,
        ambiguous: false,
        note: None,
        enums: Vec::new(),
        tables_listed: 0,
        tables_not_listed: 0,
    };
    if writers.is_empty() && readers.is_empty() {
        report.note = Some(format!(
            "no function writes it per index of a jump table and no VARIANTS array holds it, so it is not placed in an enum; the text has {string_references} code references"
        ));
        return report;
    }
    let skip: BTreeSet<u64> =
        writers.iter().map(|w| w.function).chain(readers.iter().flat_map(|r| r.functions.iter().copied())).collect();
    let found = enums::enums(writers, readers);
    let listed = tables::scan(image, &found, &skip);
    let mut copies = Copies::new(image);
    for (at, of) in found.iter().enumerate() {
        let mut row = enum_row(of);
        let rows: Vec<&Listed> = listed.iter().filter(|l| l.enum_at == at).collect();
        (row.tables, row.tables_not_listed) = table_rows(&rows, &mut copies, options);
        report.tables_listed += row.tables.len();
        report.tables_not_listed += row.tables_not_listed;
        report.enums.push(row);
    }
    report.ambiguous = report.enums.len() > 1;
    report
}
