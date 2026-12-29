/*
 * XRef — the arguments that name a part of a number on the stack
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! `*(u32 *)((u8 *)&slot_4 + 8)` in the text of an argument reads 4 bytes of the place of a `long double`. A store
//! to other bytes there leaves them, and a copy of the `long double` would not have the last two.

use std::ops::Range;

use iced_x86::Instruction;

use crate::expr::State;

/// A part of a number in a text.
#[derive(Debug, PartialEq, Eq)]
struct Part {
    /// Where it stands in the text.
    text: Range<usize>,
    /// Which bytes of the number it reads.
    bytes: Range<i64>,
}

/// The parts of the number `name` that `text` reads.
fn parts(text: &str, name: &str) -> Vec<Part> {
    let part = |(at, taken): (usize, &str)| {
        let (before, behind) = (&text[..at], &text[at + taken.len()..]);
        let (head, inside, end) = if let Some(head) = before.strip_suffix("((u8 *)") {
            let digits = behind.strip_prefix(" + ")?.split_once(')')?.0;
            (head, digits.parse().ok()?, at + taken.len() + 4 + digits.len())
        } else {
            (before, 0, at + taken.len())
        };
        if behind.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_') {
            return None;
        }
        let ty = head.strip_suffix(" *)")?.rsplit_once("*(")?;
        let size = ty.1.trim_start_matches(|c: char| c.is_ascii_alphabetic()).parse::<i64>().ok()? / 8;
        Some(Part { text: ty.0.len()..end, bytes: inside..inside + size })
    };
    text.match_indices(&format!("&{name}")).filter_map(part).collect()
}

/// Whether `text` has the number `name` itself, or its address.
pub fn reads_whole(text: &str, name: &str) -> bool {
    let mut left = text.to_owned();
    for part in parts(text, name).iter().rev() {
        left.replace_range(part.text.clone(), "");
    }
    crate::idents::has_ident(&left, name)
}

/// Whether the arguments have all parts of the number `name` that a general register holds: together they pass it.
pub fn are_all(state: &mut State, name: &str, ty: &str) -> bool {
    let (ptr, count) = (crate::abi::ptr(), crate::stack_args::places(ty));
    let mut found = std::collections::BTreeSet::new();
    for text in state.passed() {
        let own = parts(text, name).into_iter().filter(|part| part.text == (0..text.len()));
        found.extend(own.filter(|part| part.bytes.end - part.bytes.start == ptr).map(|part| part.bytes.start / ptr));
    }
    count > 1 && found.len() >= count
}

/// Before `ins` stores to the bytes `stored` of the number `name`: the arguments that read some of them get the old
/// ones.
pub fn keep(state: &mut State, ins: &Instruction, name: &str, stored: &Range<i64>, lines: &mut Vec<String>) {
    let mut kept: Vec<(String, String)> = Vec::new();
    for text in state.passed() {
        for part in parts(text, name) {
            let read = &text[part.text.clone()];
            let apart = part.bytes.end <= stored.start || stored.end <= part.bytes.start;
            if apart || kept.iter().any(|(known, _)| known == read) {
                continue;
            }
            let first = format!("old_{:x}_at{}", ins.ip(), part.bytes.start);
            // Two widths of one place, or two slots that one store changes.
            let taken = |name: &String| {
                kept.iter().any(|(_, old)| old == name) || lines.iter().any(|line| line.contains(&format!("{name} = ")))
            };
            let mut names = std::iter::once(first.clone()).chain((2..).map(|number| format!("{first}_{number}")));
            let old = names.find(|name| !taken(name)).unwrap_or(first);
            let ty = read[2..].split(' ').next().unwrap_or("u32");
            lines.push(format!("{ty} {old} = {read};"));
            kept.push((read.to_owned(), old));
        }
    }
    for (read, old) in kept {
        for text in state.passed() {
            for part in parts(text, name).into_iter().rev() {
                if text[part.text.clone()] == read {
                    text.replace_range(part.text, &old);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Part, keep, parts, reads_whole};
    use crate::expr::State;

    const UPPER: &str = "*(u32 *)((u8 *)&slot_4 + 8)";

    #[test]
    fn a_part_has_its_bytes() {
        let text = format!("({UPPER} + *(u16 *)&slot_4)");
        assert_eq!(parts(&text, "slot_4"), [Part { text: 1..28, bytes: 8..12 }, Part { text: 31..46, bytes: 0..2 }]);
        assert_eq!(parts("*(u32 *)&slot_40", "slot_4"), []);
        assert!(!reads_whole(&text, "slot_4") && reads_whole(&format!("{UPPER} + slot_4"), "slot_4"));
        assert!(reads_whole("&slot_4", "slot_4"));
    }

    #[test]
    fn a_store_to_other_bytes_changes_nothing() {
        let ins = iced_x86::Instruction::default();
        let mut state = State { pushed: vec![UPPER.to_owned()], ..State::default() };
        let mut lines = Vec::new();
        keep(&mut state, &ins, "slot_4", &(4..8), &mut lines);
        assert_eq!(lines, Vec::<String>::new());
        keep(&mut state, &ins, "slot_4", &(8..12), &mut lines);
        assert_eq!(lines, [format!("u32 old_0_at8 = {UPPER};")]);
        assert_eq!(state.pushed, ["old_0_at8"]);
    }
}
