/*
 * XRef — `changes`: the report as text and as JSON
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

use std::fmt::Write as _;
use std::io::Write;

use serde::Serialize;

use super::functions::{ConstantRow, FlowRow, Paired, Span};
use super::pairing::By;
use super::sections::ErrorRow;
use super::unpaired::FunctionRow;
use super::{Report, Section};
use crate::commands::Res;
use crate::schema::diff::Change;

/// A row as one line of text.
pub(super) trait Line {
    fn line(&self) -> String;
}

impl Line for Change {
    fn line(&self) -> String {
        format!("{} {}: {}", self.kind.label(), self.name, Self::line(self))
    }
}

fn span(s: &Span) -> String {
    format!("{}..{}", s.start, s.end)
}

/// Characters of a message template shown in a line; the JSON has the whole template.
const TEMPLATE_SHOWN: usize = 120;

fn quoted(text: Option<&String>) -> String {
    let Some(text) = text else { return "(no text)".to_owned() };
    let length = text.chars().count();
    if length <= TEMPLATE_SHOWN {
        return format!("{text:?}");
    }
    let shown: String = text.chars().take(TEMPLATE_SHOWN).collect();
    format!("{shown:?}… ({length} characters)")
}

impl Line for ErrorRow {
    fn line(&self) -> String {
        let at = |index: Option<&String>| index.map_or("?", String::as_str).to_owned();
        let what = match self.change {
            "shifted" => format!(
                "rows {} -> {} ({:+})",
                at(self.old_index.as_ref()),
                at(self.new_index.as_ref()),
                self.delta.unwrap_or(0)
            ),
            "new" => format!("new message at {}: {}", at(self.new_index.as_ref()), quoted(self.new_template.as_ref())),
            "removed" => {
                format!("removed message at {}: {}", at(self.old_index.as_ref()), quoted(self.old_template.as_ref()))
            }
            _ => format!(
                "reworded at {} -> {}: {} -> {}",
                at(self.old_index.as_ref()),
                at(self.new_index.as_ref()),
                quoted(self.old_template.as_ref()),
                quoted(self.new_template.as_ref())
            ),
        };
        format!("old {}  new {}  {what}", span(&self.old_function), span(&self.new_function))
    }
}

fn paired(p: &Paired) -> String {
    let mut text = format!("old {}  new {}", span(&p.old), span(&p.new));
    if p.by != By::Evidence.words() {
        let _ = write!(text, "  [by {}]", p.by);
    } else if p.low_score {
        let _ = write!(text, "  [low score {}]", p.score);
    }
    text
}

/// Constants named in one list of a line; the rest are counted. The JSON has them all.
const VALUES_SHOWN: usize = 6;

fn values(list: &[u64]) -> String {
    let shown: Vec<String> = list.iter().take(VALUES_SHOWN).map(|v| format!("{v} ({v:#x})")).collect();
    match (shown.is_empty(), list.len() - shown.len()) {
        (true, _) => "none".to_owned(),
        (false, 0) => shown.join(", "),
        (false, more) => format!("{}, and {more} more", shown.join(", ")),
    }
}

fn at(location: Option<&String>) -> String {
    location.map_or_else(String::new, |l| format!("  at {l}"))
}

impl Line for ConstantRow {
    fn line(&self) -> String {
        format!(
            "{}  gone {}  new {}{}",
            paired(&self.pair),
            values(&self.constants_gone),
            values(&self.constants_new),
            at(self.pair.location.as_ref())
        )
    }
}

impl Line for FlowRow {
    fn line(&self) -> String {
        let mut text = format!(
            "{}  blocks {} -> {} ({:+})  instructions {} -> {} ({:+}){}",
            paired(&self.pair),
            self.old_blocks,
            self.new_blocks,
            self.block_delta,
            self.old_instructions,
            self.new_instructions,
            self.instruction_delta,
            at(self.pair.location.as_ref())
        );
        if !self.constants_gone.is_empty() || !self.constants_new.is_empty() {
            let _ =
                write!(text, "  constants gone {} new {}", values(&self.constants_gone), values(&self.constants_new));
        }
        text
    }
}

impl Line for FunctionRow {
    fn line(&self) -> String {
        let closest = if self.closest_score == 0 { "none".to_owned() } else { self.closest_score.to_string() };
        format!(
            "{}  size {:#x}  strings {}  closest {closest}{}",
            span(&self.range),
            self.size,
            self.strings,
            at(self.location.as_ref())
        )
    }
}

pub(super) fn section<T: Serialize + Line>(out: &mut dyn Write, title: &str, s: &Section<T>) -> Res {
    // `none` is for a section with nothing in it: `--top 0` shows no row of a section that has
    // some, and a build may have only functions that are counted.
    let counted = s.counted_only.unwrap_or(0);
    match s.total {
        0 if counted > 0 => writeln!(out, "{title}: none listed")?,
        0 => writeln!(out, "{title}: none")?,
        total => writeln!(out, "{title} ({total}):")?,
    }
    // A section with no row may still have left something out: its note says what.
    if let Some(note) = &s.note {
        writeln!(out, "  note: {note}")?;
    }
    for row in &s.rows {
        writeln!(out, "  {}", row.line())?;
    }
    if s.not_shown > 0 {
        let more = if s.rows.is_empty() { "" } else { " more" };
        writeln!(out, "  {}{more} not shown (--top)", s.not_shown)?;
    }
    if counted > 0 {
        let more = if s.total == 0 { "" } else { " more" };
        writeln!(out, "  {counted}{more} without a panic location or a string, counted only")?;
    }
    Ok(())
}

pub fn text(r: &Report, out: &mut dyn Write) -> Res {
    writeln!(out, "old  {}  ({} functions)", r.old.path, r.old.functions)?;
    writeln!(out, "new  {}  ({} functions)", r.new.path, r.new.functions)?;
    let c = &r.counts;
    writeln!(
        out,
        "functions: {} unchanged, {} changed, {} paired with the same shape, {} new, {} removed",
        c.unchanged, c.changed, c.same_shape, c.new, c.removed
    )?;
    let marked = [
        (c.low_score, "pairings with a low score, marked [low score N]"),
        (c.by_call_site, "pairings by the call site of an unchanged caller, marked [by call site]"),
        (c.by_calls, "pairings whose score tied, decided by their callers and callees and marked [by calls]"),
    ];
    for (count, what) in marked.iter().filter(|(count, _)| *count > 0) {
        writeln!(out, "note: {what}: {count}")?;
    }
    writeln!(out, "note: serde rows read \"this\" as OLD and \"other\" as NEW")?;
    section(out, "serde", &r.serde)?;
    section(out, "errors", &r.errors)?;
    section(out, "constants", &r.constants)?;
    section(out, "immediates", &r.immediates)?;
    section(out, "control flow", &r.control_flow)?;
    section(out, "new functions", &r.new_functions)?;
    section(out, "removed functions", &r.removed_functions)
}

pub fn json(r: &Report, out: &mut dyn Write) -> Res {
    serde_json::to_writer_pretty(&mut *out, r)?;
    writeln!(out)?;
    Ok(())
}
