/*
 * XRef — `errors`: every variant of an error enum with its message template
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! `errors TARGET`: the enum whose `Display` names TARGET, read row by row from its jump table
//! (or from the pointer/length data table the compiler made of plain-string arms), and with
//! `--diff` the same enum in another build, paired by template text.

pub mod diff;
pub mod locate;
mod lookup;
mod render;
pub mod rows;
mod template;

use std::io::Write;
use std::ops::Range;
use std::path::PathBuf;

use crate::commands::Res;
use crate::image::Image;

/// Command-line options of `errors`.
pub struct Options {
    pub target: String,
    pub table: Option<u64>,
    pub back: u64,
    pub diff: Option<PathBuf>,
    pub json: bool,
}

/// One variant: its index, the message template (`{}` where arguments go) and how many
/// placeholders the template has. `template` is `None` when the arm names no text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub index: usize,
    pub template: Option<String>,
    pub placeholders: usize,
}

/// How the variants were stored in the binary.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    /// A relative jump table: one code arm per variant.
    JumpTable,
    /// Pointer/length pairs indexed by the discriminant: every arm was a plain string.
    DataTable,
}

/// The variants of one enum as read from one function.
#[derive(Clone, Debug)]
pub struct Enum {
    pub function: Range<u64>,
    pub table: u64,
    pub form: Form,
    pub rows: Vec<Row>,
    /// Trailing table entries that enter shared code by fall-through: read past the table's end.
    pub dropped: usize,
}

/// Confidence tier of a listing and the reason when it is not high.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Confidence {
    pub tier: &'static str,
    pub reason: Option<String>,
}

impl Enum {
    /// Rows whose arm named no text.
    fn without_text(&self) -> usize {
        self.rows.iter().filter(|row| row.template.is_none()).count()
    }

    /// `high` when every row has a text; `medium` when at most half lack one; `low` otherwise or
    /// when no table entry was kept as a variant.
    pub fn confidence(&self) -> Confidence {
        let (missing, total) = (self.without_text(), self.rows.len());
        if total == 0 {
            return Confidence { tier: "low", reason: Some("no table entry starts an arm".to_owned()) };
        }
        if missing == 0 {
            return Confidence { tier: "high", reason: None };
        }
        let tier = if missing * 2 <= total { "medium" } else { "low" };
        Confidence { tier, reason: Some(format!("{missing} of {total} arms name no text")) }
    }

    /// The rows' templates that are known.
    fn templates(&self) -> impl Iterator<Item = &str> {
        self.rows.iter().filter_map(|row| row.template.as_deref())
    }
}

pub fn run(image: &Image, options: &Options, out: &mut dyn Write) -> Res {
    let this = locate::resolve(image, &options.target, options.back, options.table)?;
    let Some(path) = &options.diff else {
        return if options.json { render::json(&this, out) } else { render::text(&this, out) };
    };
    let other_image = Image::load(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let other_image = crate::arm64::x86_64(other_image, path)?;
    let other = locate::counterpart(&other_image, &this, &options.target, options.back)?;
    let compared = diff::compare(&this.rows, &other.rows);
    if options.json {
        render::diff_json(&this, &other, &compared, out)
    } else {
        render::diff_text(&this, &other, &compared, out)
    }
}

#[cfg(test)]
mod tests;
