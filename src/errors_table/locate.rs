/*
 * XRef — Locating the enum of `errors` from a message text or an address
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A text is found the way `error` finds it (references to the text, or to a format template
//! whose piece holds it) and each reference is placed in the closest arm of its function's jump
//! tables. A text no arm names is looked for in the data tables of every function.

use std::collections::HashMap;
use std::error::Error;

use super::{Enum, rows, template::escape};
use crate::cli::hex_address;
use crate::commands::{closest_arm, function};
use crate::fmt_template::{MAX_TEXT_MATCHES, candidate_starts, verified};
use crate::image::Image;
use crate::reach::{reach, windows};
use crate::scan::{self, Hit, Query};

/// An enum a text was found in, and whether the reference lies inside the arm (not only after
/// it, in code no arm starts).
struct Candidate {
    found: Enum,
    in_arm: bool,
}

/// Addresses the look-back windows of one text may expand to before the search is refused.
const MAX_WINDOW_ADDRESSES: u64 = 1 << 20;

/// Code references to `text`: to the text itself (or up to `back` bytes before it) and to a
/// format template one of whose pieces holds it.
fn references(image: &Image, found: &[u64], len: u64, back: u64) -> Result<Vec<Hit>, String> {
    let count = u64::try_from(found.len()).unwrap_or(u64::MAX);
    if back.checked_add(1).and_then(|w| w.checked_mul(count)).is_none_or(|n| n > MAX_WINDOW_ADDRESSES) {
        return Err(format!("--back {back} over {count} matches looks at more than {MAX_WINDOW_ADDRESSES} addresses"));
    }
    let mut hits = scan::search(image, &Query::Ref(reach(image, windows(found, back)).addresses));
    if found.len() <= MAX_TEXT_MATCHES {
        let spans: Vec<(u64, u64)> = found.iter().map(|&lo| (lo, lo + len)).collect();
        let loads = scan::search(image, &Query::Ref(candidate_starts(&spans)));
        hits.extend(verified(image, loads, &spans).into_iter().map(|(hit, _)| hit));
    }
    hits.sort_by_key(|hit| hit.ip);
    hits.dedup_by_key(|hit| hit.ip);
    Ok(hits)
}

/// The data tables of every function in `image`.
fn data_tables(image: &Image) -> Vec<Enum> {
    image.functions.iter().flat_map(|f| super::lookup::data_tables(image, f, &rows::listing(image, f))).collect()
}

/// Every enum naming `text`. `Err` when the text is not in the binary. Data tables are looked
/// for when no jump-table arm names the text, or always when `data` gives them (an explicit
/// `--table` or a search in the other build, where a jump-table hit must not hide them).
fn by_text(image: &Image, text: &str, back: u64, data: Option<&[Enum]>) -> Result<Vec<Candidate>, String> {
    let found = image.find(text.as_bytes());
    if found.is_empty() {
        return Err(format!("text {text:?} not found"));
    }
    let len = u64::try_from(text.len()).map_err(|e| e.to_string())?;
    let mut grouped: HashMap<(u64, u64), bool> = HashMap::new();
    let mut scans: HashMap<u64, rows::Scan> = HashMap::new();
    for hit in references(image, &found, len, back)? {
        let scan = scans.entry(hit.function.start).or_insert_with(|| rows::Scan::new(image, &hit.function));
        // Two tables may enter one message block: each whose closest arm is the closest of all
        // names the text, so `--table` can pick either.
        let nearest: Vec<(u64, u64, u64)> = scan
            .tables
            .iter()
            .filter_map(|t| closest_arm(std::slice::from_ref(t), hit.ip))
            .map(|(distance, table, _, arm)| (distance, table.base, arm))
            .collect();
        let Some(closest) = nearest.iter().map(|&(distance, ..)| distance).min() else { continue };
        for &(_, base, arm) in nearest.iter().filter(|&&(distance, ..)| distance == closest) {
            *grouped.entry((hit.function.start, base)).or_default() |= scan.in_block(arm, hit.ip);
        }
    }
    let mut out: Vec<Candidate> = grouped
        .into_iter()
        .filter_map(|((start, base), in_arm)| {
            Some(Candidate { found: scans.get(&start)?.of_jump_table(image, base)?, in_arm })
        })
        .collect();
    if out.is_empty() || data.is_some() {
        let computed;
        let tables = if let Some(tables) = data {
            tables
        } else {
            computed = data_tables(image);
            &computed
        };
        let wanted = escape(text);
        out.extend(
            tables
                .iter()
                .filter(|e| e.templates().any(|t| t.contains(&wanted)))
                .map(|found| Candidate { found: found.clone(), in_arm: true }),
        );
    }
    out.sort_by_key(|c| (c.found.function.start, c.found.table));
    Ok(out)
}

fn describe(candidates: &[Candidate]) -> String {
    use std::fmt::Write as _;
    candidates.iter().fold(String::new(), |mut text, c| {
        let e = &c.found;
        let named = if c.in_arm { "" } else { ", referenced after an arm" };
        let _ = write!(
            text,
            "\n  table {:#x} in {:#x}..{:#x} ({} variants{named})",
            e.table,
            e.function.start,
            e.function.end,
            e.rows.len()
        );
        text
    })
}

/// The largest table of the function holding `addr`, or the one at `table`.
fn by_address(image: &Image, addr: u64, table: Option<u64>) -> Result<Enum, Box<dyn Error>> {
    let f = function(image, addr)?;
    let found = rows::all_in(image, &f);
    let picked = match table {
        Some(base) => found.into_iter().find(|e| e.table == base),
        None => found.into_iter().max_by_key(|e| e.rows.len()),
    };
    let which = table.map_or_else(String::new, |b| format!(" at {b:#x}"));
    picked.ok_or_else(|| format!("no jump table or data table{which} in {:#x}..{:#x}", f.start, f.end).into())
}

/// The enum TARGET (a text or a `0x` address) names in `image`.
pub fn resolve(image: &Image, target: &str, back: u64, table: Option<u64>) -> Result<Enum, Box<dyn Error>> {
    if let Some(addr) = hex_address(target) {
        return by_address(image, addr, table);
    }
    let data = table.map(|_| data_tables(image));
    let mut candidates = by_text(image, target, back, data.as_deref())?;
    if candidates.is_empty() {
        return Err(format!("text {target:?} is not named by any jump-table arm or data table").into());
    }
    if let Some(base) = table {
        let listed = describe(&candidates);
        return candidates.iter().position(|c| c.found.table == base).map_or_else(
            || Err(format!("no table at {base:#x} names {target:?}; the tables that do:{listed}").into()),
            |at| Ok(candidates.swap_remove(at).found),
        );
    }
    let naming: Vec<usize> = (0..candidates.len()).filter(|&k| candidates[k].in_arm).collect();
    match (candidates.len(), naming.as_slice()) {
        (1, _) => Ok(candidates.swap_remove(0).found),
        (_, &[only]) => Ok(candidates.swap_remove(only).found),
        _ => Err(format!(
            "{target:?} is referenced from {} tables; pass --table with one of:{}",
            candidates.len(),
            describe(&candidates)
        )
        .into()),
    }
}

/// The longest literal piece of a template, unescaped: a text to find the template by.
fn longest_piece(template: &str) -> Option<String> {
    let mut pieces = vec![String::new()];
    let mut chars = template.chars().peekable();
    while let Some(c) = chars.next() {
        match (c, chars.peek()) {
            ('{', Some('{')) | ('}', Some('}')) => {
                chars.next();
                pieces.last_mut()?.push(c);
            }
            ('{', Some('}')) => {
                chars.next();
                pieces.push(String::new());
            }
            _ => pieces.last_mut()?.push(c),
        }
    }
    pieces.into_iter().max_by_key(String::len).filter(|text| text.trim().len() >= 4)
}

/// How many of `this`'s templates `other` has too, counting repeats once per match.
pub fn shared(this: &Enum, other: &Enum) -> usize {
    let mut left: HashMap<&str, usize> = HashMap::new();
    for t in other.templates() {
        *left.entry(t).or_default() += 1;
    }
    this.templates()
        .filter(|t| match left.get_mut(t) {
            Some(n) if *n > 0 => {
                *n -= 1;
                true
            }
            _ => false,
        })
        .count()
}

/// Templates of this enum whose texts are looked up in the other binary for an address TARGET.
const PROBES: usize = 8;

/// The texts `this` enum is looked for by in another binary: `text` (a text TARGET) first, then
/// the longest piece of its longest templates, [`PROBES`] different ones at most.
fn probes(this: &Enum, text: Option<&str>) -> Vec<String> {
    let mut templates: Vec<&str> = this.templates().collect();
    templates.sort_by_key(|t| std::cmp::Reverse(t.len()));
    let mut texts: Vec<String> = text.map(str::to_owned).into_iter().collect();
    let limit = texts.len() + PROBES;
    for piece in templates.into_iter().filter_map(longest_piece) {
        if texts.len() == limit {
            break;
        }
        if !texts.contains(&piece) {
            texts.push(piece);
        }
    }
    texts
}

/// The same enum in `other`: among the tables naming the TARGET text (when it is one) or the
/// texts of this enum's longest templates, the one sharing the most templates. A tie between
/// tables is reported, not resolved.
pub fn counterpart(other: &Image, this: &Enum, target: &str, back: u64) -> Result<Enum, Box<dyn Error>> {
    let texts = probes(this, hex_address(target).is_none().then_some(target));
    if texts.is_empty() {
        return Err("no message of this enum is long enough to look for in the other binary (4 bytes at least)".into());
    }
    let mut pool: Vec<Candidate> = Vec::new();
    let mut errors: Vec<String> = Vec::new();
    let data = data_tables(other);
    for text in &texts {
        match by_text(other, text, back, Some(&data)) {
            Ok(found) => pool.extend(found),
            Err(e) => errors.push(e),
        }
    }
    if pool.is_empty() && errors.len() == texts.len() {
        return Err(format!("in the other binary: {}", errors.join("; ")).into());
    }
    pool.sort_by_key(|c| (c.found.function.start, c.found.table));
    pool.dedup_by_key(|c| (c.found.function.start, c.found.table));
    let best = pool.iter().map(|c| shared(this, &c.found)).max().unwrap_or(0);
    if best == 0 {
        return Err("no table in the other binary shares a template with this one".into());
    }
    let mut top: Vec<Candidate> = pool.into_iter().filter(|c| shared(this, &c.found) == best).collect();
    if top.len() > 1 {
        return Err(format!(
            "{} tables in the other binary share {best} templates with this one:{}",
            top.len(),
            describe(&top)
        )
        .into());
    }
    Ok(top.swap_remove(0).found)
}

#[cfg(test)]
mod tests {
    use super::{longest_piece, probes};
    use crate::errors_table::{Enum, Form, Row};

    #[test]
    fn errors_table_probes_skip_repeated_messages() {
        let row = |index, text: &str| Row { index, template: Some(text.to_owned()), placeholders: 0 };
        let mut rows: Vec<Row> = (0..9).map(|index| row(index, "the same long message")).collect();
        rows.push(row(9, "short one"));
        let this = Enum { function: 0..1, table: 0, form: Form::JumpTable, rows, dropped: 0 };
        assert_eq!(probes(&this, None), ["the same long message", "short one"]);
        assert_eq!(probes(&this, Some("short one")), ["short one", "the same long message"]);
        let short = Enum { rows: vec![row(0, "ab")], ..this };
        assert_eq!(probes(&short, None), Vec::<String>::new());
    }

    #[test]
    fn errors_table_longest_piece_keeps_escaped_braces_literal() {
        assert_eq!(longest_piece("ab{{}}cd").as_deref(), Some("ab{}cd"));
        assert_eq!(longest_piece("x {} the longer piece").as_deref(), Some(" the longer piece"));
        assert_eq!(longest_piece("{}ab{}"), None);
    }
}
