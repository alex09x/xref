/*
 * xref — Ultra blazing fast cross-references of an x86-64 ELF binary
 * Copyright (c) 2026 Alexander Panasenko
 *
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! The addresses the structurer sees for the blocks of a method. Three places can have one IL
//! offset: the end of a try block or handler, the code behind the whole statement, and a try
//! statement whose first instruction is the first of the try block. A key tells them apart, and the
//! finished listing gets `IL_xxxx` names back.

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::ops::Range;

use super::idioms::is_word;

const SHIFT: u32 = 16;

/// A part of the code that is structured on its own: the method, a try block or a handler.
pub(super) struct Frame {
    pub(super) range: Range<u32>,
    /// Where the code goes on behind the statement this is a part of.
    pub(super) exit: Option<u32>,
}

/// The key of the block at `offset`. The first block of a region is not the statement around it.
fn at(frame: &Frame, depth: usize, offset: u32) -> u64 {
    let own = if offset == frame.range.start { u64::try_from(depth).unwrap_or(0) } else { 0 };
    u64::from(offset) << SHIFT | own
}

/// The key of the end of a region, behind all its blocks and before any other place.
fn end(frame: &Frame, depth: usize) -> u64 {
    (u64::from(frame.range.end) << SHIFT) - 1 - u64::try_from(depth).unwrap_or(0)
}

/// The key of the block at `offset` in the innermost of `frames`.
pub(super) fn block(frames: &[Frame], offset: u32) -> u64 {
    frames.last().map_or_else(|| u64::from(offset) << SHIFT, |frame| at(frame, frames.len() - 1, offset))
}

/// The key of the end of the innermost of `frames`.
pub(super) fn end_of(frames: &[Frame]) -> u64 {
    frames.last().map_or(0, |frame| end(frame, frames.len() - 1))
}

/// Where a jump to `target` from the innermost of `frames` goes: to a block there, to the end of a
/// region that goes on at `target`, or to a block of the code around it.
pub(super) fn target(frames: &[Frame], target: u32) -> u64 {
    let found = frames.iter().enumerate().rev().find_map(|(depth, frame)| {
        if frame.range.contains(&target) {
            Some(at(frame, depth, target))
        } else {
            (frame.exit == Some(target)).then(|| end(frame, depth))
        }
    });
    found.unwrap_or_else(|| u64::from(target) << SHIFT)
}

/// The name of the place `key` without its `IL_`.
fn plain_name(key: u64) -> String {
    let (offset, own) = (key >> SHIFT, key & ((1 << SHIFT) - 1));
    // The keys of ends count down from the offset behind the region.
    if own >= 1 << (SHIFT - 1) { format!("{:04x}_end", offset + 1) } else { format!("{offset:04x}") }
}

/// The key in `L_<key>`, `goto L_<key>;` or `skip_<key>` at the start of `text`, and its length.
fn key_of(text: &str) -> Option<(u64, usize)> {
    let digits = text.len() - text.trim_start_matches(|c: char| c.is_ascii_hexdigit()).len();
    let whole = !text[digits..].chars().next().is_some_and(is_word);
    u64::from_str_radix(&text[..digits], 16).ok().filter(|_| whole).map(|key| (key, digits))
}

/// The label a line sets, or goes to at its end, with where the key stands in the line.
fn label_in(line: &str) -> Option<(usize, u64, usize)> {
    let text = line.trim_start();
    let start = if text.starts_with("L_") && text.ends_with(':') {
        line.len() - text.len()
    } else {
        // The text of a statement ends with the `goto`, so no string literal is read as one.
        line.strip_suffix(';')?.rfind("goto L_").map(|at| at + 5)?
    };
    let (key, digits) = key_of(&line[start + 2..])?;
    (line[start + 2 + digits..].len() == 1).then_some((start, key, digits))
}

/// Gives the labels, gotos and skip flags of a method their `IL_xxxx` and `skip_xxxx` names.
pub(super) fn name_places(lines: &mut [String]) {
    let mut names: HashMap<u64, String> = HashMap::new();
    let mut taken: HashSet<String> = HashSet::new();
    let mut name = |key: u64| -> String {
        let made = names.entry(key).or_insert_with(|| {
            let plain = plain_name(key);
            let free = (1_u32..).map(|n| if n == 1 { plain.clone() } else { format!("{plain}_{n}") });
            free.into_iter().find(|name| taken.insert(name.clone())).unwrap_or(plain)
        });
        made.clone()
    };
    for line in lines.iter_mut() {
        if let Some((start, key, digits)) = label_in(line) {
            line.replace_range(start..start + 2 + digits, &format!("IL_{}", name(key)));
        }
    }
    let flags: Vec<(String, u64)> = lines
        .iter()
        .filter_map(|line| line.trim_start().strip_prefix("u8 skip_"))
        .filter_map(|rest| key_of(rest).map(|(key, digits)| (rest[..digits].to_owned(), key)))
        .collect();
    // Through names no flag has: the new name of one can be the old name of another.
    let mut renamed: Vec<(String, String)> = Vec::new();
    for (index, (digits, key)) in flags.into_iter().enumerate() {
        let between = format!("skip_of_{index}");
        renamed.push((format!("skip_{digits}"), between.clone()));
        renamed.push((between, format!("skip_{}", name(key).trim_start_matches('0'))));
    }
    renamed.sort_by_key(|(from, _)| from.starts_with("skip_of_"));
    for (from, to) in renamed {
        for line in lines.iter_mut().filter(|line| line.contains(&from)) {
            *line = super::idioms::replace_word(line, &from, &to);
        }
    }
}

/// Says at each `goto` whose label the listing does not have that it is missing, and counts them.
pub(super) fn missing_labels(lines: &mut [String]) -> usize {
    let set: HashSet<String> = lines
        .iter()
        .filter_map(|line| line.trim_start().strip_suffix(':'))
        .filter(|name| name.starts_with("IL_"))
        .map(str::to_owned)
        .collect();
    let mut count = 0;
    for line in lines {
        let Some((_, name)) = line.strip_suffix(';').and_then(|text| text.rsplit_once("goto IL_")) else { continue };
        if name.chars().all(is_word) && !set.contains(&format!("IL_{name}")) {
            let note = format!(" // IL_{name} is not in this listing");
            let _ = write!(line, "{note}");
            count += 1;
        }
    }
    count
}

#[cfg(test)]
mod tests {
    use super::{Frame, block, end_of, missing_labels, name_places, target};

    #[test]
    fn places_at_one_offset_have_keys_and_names_of_their_own() {
        let method = || Frame { range: 0..0x40, exit: None };
        let inner = || Frame { range: 0x10..0x20, exit: Some(0x20) };
        let frames = [method(), inner()];
        // The try block starts where its statement does, and ends where the code behind it starts.
        assert_ne!(block(&frames, 0x10), block(&frames[..1], 0x10));
        assert_eq!(target(&frames, 0x20), end_of(&frames));
        assert_ne!(end_of(&frames), block(&frames[..1], 0x20));
        assert!(block(&frames, 0x1f) < end_of(&frames) && end_of(&frames) < block(&frames[..1], 0x20));
        assert_eq!(target(&frames, 0x30), block(&frames[..1], 0x30));

        let (first, own) = (block(&frames[..1], 0x10), block(&frames, 0x10));
        let mut lines = vec![
            format!("L_{first:x}:"),
            format!("  L_{own:x}:"),
            format!("  u8 skip_{:x} = 0;", target(&frames, 0x30)),
            format!("  if (!skip_{:x}) {{", target(&frames, 0x30)),
            format!("  Print(\"goto L_{first:x};\");"),
            format!("  if (a) goto L_{own:x};"),
            format!("  goto L_{:x};", end_of(&frames)),
            format!("  goto L_{first:x};"),
        ];
        name_places(&mut lines);
        assert_eq!(missing_labels(&mut lines), 1);
        assert_eq!(
            lines,
            [
                "IL_0010:".to_owned(),
                "  IL_0010_2:".to_owned(),
                "  u8 skip_30 = 0;".to_owned(),
                "  if (!skip_30) {".to_owned(),
                format!("  Print(\"goto L_{first:x};\");"),
                "  if (a) goto IL_0010_2;".to_owned(),
                "  goto IL_0020_end; // IL_0020_end is not in this listing".to_owned(),
                "  goto IL_0010;".to_owned(),
            ]
        );
    }
}
