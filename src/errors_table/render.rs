/*
 * XRef — Output of `errors`: the variant listing and the diff, as text and as JSON
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Text and JSON (`schema_version` 1) renderings. Field names are part of the documented format
//! (docs/cli/errors.md) and stay stable.

use std::io::Write;

use serde::Serialize;

use super::diff::{Diff, Run};
use super::{Enum, Form, Row};
use crate::commands::Res;

const SCHEMA_VERSION: u32 = 1;

const fn form_name(form: Form) -> &'static str {
    match form {
        Form::JumpTable => "jump_table",
        Form::DataTable => "data_table",
    }
}

const fn form_text(form: Form) -> &'static str {
    match form {
        Form::JumpTable => "jump table",
        Form::DataTable => "data table (pointer/length pairs indexed by the discriminant)",
    }
}

/// Notes on what was left out of a listing.
fn notes(e: &Enum) -> Vec<String> {
    let mut notes = Vec::new();
    if e.dropped > 0 {
        notes.push(format!(
            "{} trailing table entries enter shared code by fall-through and are not counted as variants",
            e.dropped
        ));
    }
    notes
}

fn header(e: &Enum) -> String {
    let confidence = e.confidence();
    let reason = confidence.reason.map_or_else(String::new, |r| format!(" ({r})"));
    format!(
        "function {:#x}..{:#x}  table {:#x}  {}  {} variants  confidence {}{reason}",
        e.function.start,
        e.function.end,
        e.table,
        form_text(e.form),
        e.rows.len(),
        confidence.tier
    )
}

fn row_text(row: &Row) -> String {
    let i = row.index;
    row.template.as_ref().map_or_else(
        || format!("{i} ({i:#x})  (no text)"),
        |t| format!("{i} ({i:#x})  {t:?}  {} placeholders", row.placeholders),
    )
}

pub fn text(e: &Enum, out: &mut dyn Write) -> Res {
    writeln!(out, "{}", header(e))?;
    for note in notes(e) {
        writeln!(out, "note: {note}")?;
    }
    for row in &e.rows {
        writeln!(out, "{}", row_text(row))?;
    }
    Ok(())
}

#[derive(Serialize)]
struct RowJson<'a> {
    index: usize,
    template: Option<&'a str>,
    placeholders: usize,
}

#[derive(Serialize)]
struct EnumJson<'a> {
    function_start: u64,
    function_end: u64,
    table: u64,
    form: &'static str,
    variants: usize,
    confidence: &'static str,
    confidence_reason: Option<String>,
    notes: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    rows: Option<Vec<RowJson<'a>>>,
}

fn rows_json(rows: &[Row]) -> Vec<RowJson<'_>> {
    rows.iter().map(one).collect()
}

fn enum_json(e: &Enum, with_rows: bool) -> EnumJson<'_> {
    let confidence = e.confidence();
    EnumJson {
        function_start: e.function.start,
        function_end: e.function.end,
        table: e.table,
        form: form_name(e.form),
        variants: e.rows.len(),
        confidence: confidence.tier,
        confidence_reason: confidence.reason,
        notes: notes(e),
        rows: with_rows.then(|| rows_json(&e.rows)),
    }
}

#[derive(Serialize)]
struct Listing<'a> {
    schema_version: u32,
    #[serde(flatten)]
    listing: EnumJson<'a>,
}

pub fn json(e: &Enum, out: &mut dyn Write) -> Res {
    serde_json::to_writer_pretty(&mut *out, &Listing { schema_version: SCHEMA_VERSION, listing: enum_json(e, true) })?;
    writeln!(out)?;
    Ok(())
}

fn range(run: &Run) -> String {
    format!("{}..={}", run.this.start(), run.this.end())
}

fn section(out: &mut dyn Write, title: &str, lines: &[String]) -> Res {
    if lines.is_empty() {
        writeln!(out, "{title}: none")?;
    } else {
        writeln!(out, "{title}:")?;
        for line in lines {
            writeln!(out, "  {line}")?;
        }
    }
    Ok(())
}

pub fn diff_text(this: &Enum, other: &Enum, d: &Diff, out: &mut dyn Write) -> Res {
    writeln!(out, "this   {}", header(this))?;
    writeln!(out, "other  {}", header(other))?;
    for note in notes(this) {
        writeln!(out, "note (this): {note}")?;
    }
    for note in notes(other) {
        writeln!(out, "note (other): {note}")?;
    }
    if d.untexted != (0, 0) {
        writeln!(
            out,
            "note: rows without text are not compared ({} in this, {} in other)",
            d.untexted.0, d.untexted.1
        )?;
    }
    if d.ambiguous > 0 {
        writeln!(
            out,
            "note: {} gaps between paired rows hold a different number of unpaired rows on each side; \
             which of them changed text cannot be told, so they are listed as only in this or other",
            d.ambiguous
        )?;
    }
    section(out, "unchanged", &d.unchanged.iter().map(range).collect::<Vec<_>>())?;
    let shifted: Vec<String> =
        d.shifted.iter().map(|run| format!("{} -> {:+}  (other {:?})", range(run), run.delta, run.other())).collect();
    section(out, "shifted", &shifted)?;
    section(out, "only in this", &d.only_this.iter().map(row_text).collect::<Vec<_>>())?;
    section(out, "only in other", &d.only_other.iter().map(row_text).collect::<Vec<_>>())?;
    let changed: Vec<String> =
        d.changed.iter().map(|c| format!("this {}  other {}", row_text(&c.this), row_text(&c.other))).collect();
    section(out, "changed", &changed)
}

#[derive(Serialize)]
struct RunJson {
    this_start: usize,
    this_end: usize,
    other_start: usize,
    other_end: usize,
    delta: i64,
}

#[derive(Serialize)]
struct ChangedJson<'a> {
    this: RowJson<'a>,
    other: RowJson<'a>,
}

#[derive(Serialize)]
struct DiffJson<'a> {
    schema_version: u32,
    this: EnumJson<'a>,
    other: EnumJson<'a>,
    unchanged: Vec<RunJson>,
    shifted: Vec<RunJson>,
    only_this: Vec<RowJson<'a>>,
    only_other: Vec<RowJson<'a>>,
    changed: Vec<ChangedJson<'a>>,
    untexted_this: usize,
    untexted_other: usize,
    #[serde(skip_serializing_if = "is_zero")]
    ambiguous_gaps: usize,
}

#[allow(clippy::trivially_copy_pass_by_ref)] // serde passes the field by reference.
const fn is_zero(n: &usize) -> bool {
    *n == 0
}

fn run_json(run: &Run) -> RunJson {
    let other = run.other();
    RunJson {
        this_start: *run.this.start(),
        this_end: *run.this.end(),
        other_start: *other.start(),
        other_end: *other.end(),
        delta: run.delta,
    }
}

pub fn diff_json(this: &Enum, other: &Enum, d: &Diff, out: &mut dyn Write) -> Res {
    let report = DiffJson {
        schema_version: SCHEMA_VERSION,
        this: enum_json(this, false),
        other: enum_json(other, false),
        unchanged: d.unchanged.iter().map(run_json).collect(),
        shifted: d.shifted.iter().map(run_json).collect(),
        only_this: rows_json(&d.only_this),
        only_other: rows_json(&d.only_other),
        changed: d.changed.iter().map(|c| ChangedJson { this: one(&c.this), other: one(&c.other) }).collect(),
        untexted_this: d.untexted.0,
        untexted_other: d.untexted.1,
        ambiguous_gaps: d.ambiguous,
    };
    serde_json::to_writer_pretty(&mut *out, &report)?;
    writeln!(out)?;
    Ok(())
}

fn one(r: &Row) -> RowJson<'_> {
    RowJson { index: r.index, template: r.template.as_deref(), placeholders: r.placeholders }
}
