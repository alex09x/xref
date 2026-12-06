/*
 * XRef — `changes`: what changed between two builds of one program, in one ranked report
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! `changes OLD NEW` composes `schema --diff`, `errors --diff` and the evidence `match` scores
//! with: serde shapes, error tables, then every function of both builds paired once (by code,
//! by evidence, by call site), the pairs whose constants or control flow differ, and the
//! functions in one build only.

mod calls;
mod callsite;
mod functions;
mod lines;
mod pairing;
mod render;
mod sections;
mod shape;
mod unpaired;

use std::io::Write;
use std::path::PathBuf;

use clap::Args;
use serde::Serialize;

use crate::commands::Res;
use crate::image::Image;
use crate::matching::build_sigs;
use crate::schema::diff::Change;
use functions::{ConstantRow, FlowRow};
use pairing::By;
use sections::ErrorRow;
use unpaired::FunctionRow;

#[derive(Args, Debug)]
pub struct ChangesArgs {
    /// The old build: what the report reads as before
    pub old: PathBuf,
    /// The new build: what the report reads as after
    pub new: PathBuf,
    /// Rows shown in each section; the rest are counted
    #[arg(long, default_value_t = 20)]
    pub top: usize,
    /// Emit the report as JSON (`schema_version` 1)
    #[arg(long)]
    pub json: bool,
}

/// One section: at most `--top` rows, how many more there are, and why it is empty when there
/// was nothing to read.
#[derive(Debug, Serialize)]
pub struct Section<T> {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    pub total: usize,
    pub not_shown: usize,
    /// Functions in one build only without a panic location or a string: counted, not listed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub counted_only: Option<usize>,
    pub rows: Vec<T>,
}

impl<T> Section<T> {
    fn new(mut rows: Vec<T>, top: usize, note: Option<String>) -> Self {
        let total = rows.len();
        rows.truncate(top);
        Self { note, total, not_shown: total - rows.len(), counted_only: None, rows }
    }
}

#[derive(Debug, Serialize)]
pub struct Build {
    pub path: String,
    pub functions: usize,
}

#[derive(Debug, Serialize)]
pub struct Counts {
    /// Same code in both builds.
    pub unchanged: usize,
    /// Paired and in the constants or the control flow section.
    pub changed: usize,
    /// Paired, other code, same block and instruction counts and constants.
    pub same_shape: usize,
    pub new: usize,
    pub removed: usize,
    /// Pairings marked low score.
    pub low_score: usize,
    /// Pairings made by a call site of an unchanged caller, whatever their score.
    pub by_call_site: usize,
    /// Pairings whose score tied, decided by the calls to and from the two functions.
    pub by_calls: usize,
}

#[derive(Debug, Serialize)]
pub struct Report {
    pub schema_version: u32,
    pub old: Build,
    pub new: Build,
    pub counts: Counts,
    pub serde: Section<Change>,
    pub errors: Section<ErrorRow>,
    pub constants: Section<ConstantRow>,
    /// Pairs with the same shape whose immediates differ, small ones included.
    pub immediates: Section<ConstantRow>,
    pub control_flow: Section<FlowRow>,
    pub new_functions: Section<FunctionRow>,
    pub removed_functions: Section<FunctionRow>,
}

fn load(path: &std::path::Path) -> Result<Image, String> {
    crate::arm64::x86_64(Image::load(path).map_err(|e| format!("{}: {e}", path.display()))?, path)
}

/// The report on `old` and `new`, with at most `top` rows in each section.
pub fn report(old: &Image, new: &Image, paths: (&str, &str), top: usize) -> Report {
    let ((old_sigs, old_graph), (new_sigs, new_graph)) = rayon::join(|| build_sigs(old), || build_sigs(new));
    let mut pairing = pairing::pair(&old_sigs, &new_sigs);
    callsite::extend(&mut pairing, (&old_sigs, &new_sigs), (&old_graph, &new_graph));
    calls::extend(&mut pairing, (&old_sigs, &new_sigs), (&old_graph, &new_graph));
    let found = functions::classify((old, new), &old_sigs, &new_sigs, &pairing);
    let (serde_rows, serde_note) = sections::serde(old, new);
    let (error_rows, error_note) = sections::errors(old, new);
    let counts = Counts {
        unchanged: pairing.same.len(),
        changed: found.constants.len() + found.flow.len(),
        same_shape: found.same_shape,
        new: pairing.added.len(),
        removed: pairing.removed.len(),
        low_score: pairing.matched.iter().filter(|p| p.low).count(),
        by_call_site: pairing.matched.iter().filter(|p| p.by == By::CallSite).count(),
        by_calls: pairing.matched.iter().filter(|p| p.by == By::Calls).count(),
    };
    let mut new_functions = Section::new(found.added, top, None);
    new_functions.counted_only = Some(found.bare.0);
    let mut removed_functions = Section::new(found.removed, top, None);
    removed_functions.counted_only = Some(found.bare.1);
    Report {
        schema_version: 1,
        old: Build { path: paths.0.to_owned(), functions: old.functions.len() },
        new: Build { path: paths.1.to_owned(), functions: new.functions.len() },
        counts,
        serde: Section::new(serde_rows, top, serde_note),
        errors: Section::new(error_rows, top, error_note),
        constants: Section::new(found.constants, top, None),
        immediates: Section::new(found.immediates, top, None),
        control_flow: Section::new(found.flow, top, None),
        new_functions,
        removed_functions,
    }
}

/// `changes` needs no `--bin`: `main` hands it over before loading one.
pub fn run(args: &ChangesArgs, out: &mut dyn Write) -> Res {
    let (old, new) = (load(&args.old)?, load(&args.new)?);
    let paths = (args.old.to_string_lossy(), args.new.to_string_lossy());
    let report = report(&old, &new, (&paths.0, &paths.1), args.top);
    if args.json { render::json(&report, out) } else { render::text(&report, out) }
}

#[cfg(test)]
mod tests;
