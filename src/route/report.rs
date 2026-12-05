/*
 * XRef — route: the report of one variant name and its text and JSON forms
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

use std::fmt::Write as _;
use std::io::Write;

use serde::Serialize;

use crate::commands::Res;
use crate::origin::dispatch::Tag;

#[derive(Debug, Serialize)]
pub struct Report {
    pub schema_version: u32,
    pub name: String,
    /// Code references to the text, whatever reads it.
    pub string_references: usize,
    pub ambiguous: bool,
    /// Why no enum is reported, when none is.
    pub note: Option<String>,
    pub enums: Vec<EnumRow>,
    pub tables_listed: usize,
    pub tables_not_listed: usize,
}

#[derive(Debug, Serialize)]
pub struct EnumRow {
    pub label: String,
    pub variants: usize,
    pub index: usize,
    pub writers: Vec<WriterRow>,
    pub arrays: Vec<ArrayRow>,
    pub tables: Vec<TableRow>,
    pub tables_not_listed: usize,
}

#[derive(Debug, Serialize)]
pub struct WriterRow {
    pub function: String,
    pub table: String,
    pub arm: usize,
    pub tag: String,
}

#[derive(Debug, Serialize)]
pub struct ArrayRow {
    pub address: String,
    pub position: usize,
    pub functions: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct TableRow {
    pub function: String,
    pub table: String,
    /// What ties the table to the enum: `niche tag`, `plain tag` or `arm count`.
    pub tied_by: &'static str,
    pub confidence: &'static str,
    pub confidence_reason: Option<String>,
    pub distinct_handlers: usize,
    pub handlers: Vec<Handler>,
    /// The table in the other copies of the function, with what the arm calls there.
    pub copies: Vec<CopyRow>,
}

#[derive(Debug, Serialize)]
pub struct CopyRow {
    pub function: String,
    pub table: String,
    pub handlers: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct Handler {
    pub address: String,
    pub copies: Vec<String>,
    pub callees: Vec<Callee>,
}

#[derive(Debug, Serialize)]
pub struct Callee {
    pub address: String,
    pub copies: Vec<String>,
    pub callees: Vec<Self>,
}

pub fn hex(address: u64) -> String {
    format!("{address:#x}")
}

/// The tag a table is dispatched on, in words.
pub fn tag_words(tag: Option<&Tag>) -> String {
    let Some(tag) = tag else { return "no tag load found".to_owned() };
    let mut text = format!("{} [{:?}+{:#x}]", tag.type_name(), tag.base, tag.displacement).to_ascii_lowercase();
    if tag.bias != 0 {
        let _ = write!(text, " = index + {:#x}", tag.bias);
    }
    if let Some(dataful) = tag.dataful {
        let _ = write!(text, ", dataful index {dataful}");
    }
    text
}

pub fn write_json(report: &Report, out: &mut dyn Write) -> Res {
    serde_json::to_writer_pretty(&mut *out, report)?;
    writeln!(out)?;
    Ok(())
}

fn write_callees(callees: &[Callee], depth: usize, out: &mut dyn Write) -> Res {
    for callee in callees {
        writeln!(out, "{:indent$}callee {}{}", "", callee.address, copies(&callee.copies), indent = 6 + 2 * depth)?;
        write_callees(&callee.callees, depth + 1, out)?;
    }
    Ok(())
}

/// Copies of a function written out on its line; the JSON has them all.
const COPIES_SHOWN: usize = 8;

/// The other copies of a function, after its address.
fn copies(of: &[String]) -> String {
    let shown = &of[..of.len().min(COPIES_SHOWN)];
    match of.len() - shown.len() {
        _ if of.is_empty() => String::new(),
        0 => format!("  copies {}", shown.join(", ")),
        more => format!("  copies {}, and {more} more", shown.join(", ")),
    }
}

fn write_table(table: &TableRow, out: &mut dyn Write) -> Res {
    let reason = table.confidence_reason.as_ref().map(|r| format!(" ({r})")).unwrap_or_default();
    writeln!(
        out,
        "  table {} in {}  by {}  {}{reason}  distinct_handlers {}",
        table.table, table.function, table.tied_by, table.confidence, table.distinct_handlers
    )?;
    for handler in &table.handlers {
        writeln!(out, "    handler {}{}", handler.address, copies(&handler.copies))?;
        write_callees(&handler.callees, 0, out)?;
    }
    for copy in &table.copies {
        writeln!(out, "    copy {}  table {}  handlers {}", copy.function, copy.table, copy.handlers.join(", "))?;
    }
    Ok(())
}

pub fn write_text(report: &Report, out: &mut dyn Write) -> Res {
    if let Some(note) = &report.note {
        writeln!(out, "{:?}: {note}", report.name)?;
        return Ok(());
    }
    for found in &report.enums {
        writeln!(out, "enum {}  {} variants  {:?} index {}", found.label, found.variants, report.name, found.index)?;
        for w in &found.writers {
            writeln!(out, "  writer {}  table {}  arm {}  tag {}", w.function, w.table, w.arm, w.tag)?;
        }
        for a in &found.arrays {
            writeln!(out, "  array {}  position {}  passed by {}", a.address, a.position, a.functions.join(", "))?;
        }
        for table in &found.tables {
            write_table(table, out)?;
        }
        if found.tables.is_empty() {
            writeln!(out, "  no dispatch table over this enum has a call of its own in the arm of {:?}", report.name)?;
        }
        if found.tables_not_listed > 0 {
            writeln!(out, "  {} more tables not listed", found.tables_not_listed)?;
        }
    }
    writeln!(
        out,
        "{} enums; {} tables listed, {} not listed{}",
        report.enums.len(),
        report.tables_listed,
        report.tables_not_listed,
        if report.ambiguous { "; ambiguous" } else { "" }
    )?;
    Ok(())
}
