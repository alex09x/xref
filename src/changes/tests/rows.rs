/*
 * XRef — `changes`: unit tests of the rows, their order, the error tables and the text lines
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

use std::collections::BTreeSet;

use super::sig;
use crate::changes::Section;
use crate::changes::functions::{
    Changed, ConstantRow, FlowRow, Paired, Span, absolute, location, rank_constants, rank_flow, row,
};
use crate::changes::pairing::{By, pair};
use crate::changes::render::{Line, section};
use crate::changes::sections::{ErrorRow, compared};
use crate::changes::shape::Shape;
use crate::changes::unpaired::{FunctionRow, rank, unpaired};
use crate::errors_table::{Enum, Form, Row};
use crate::matching::FnSig;

#[test]
fn changes_ranking_puts_the_program_s_own_source_first() {
    let at = |location: &str, row: Paired| Paired { location: Some(location.to_owned()), ..row };
    let constant = |old: u64, location: &str, gone: &[u64]| ConstantRow {
        pair: at(location, paired(old)),
        constants_gone: gone.to_vec(),
        constants_new: Vec::new(),
    };
    let mut rows = vec![
        constant(0x100, "/cargo/registry/dep-1.0.0/src/lib.rs:5", &[7]),
        constant(0x200, "src/main.rs:9", &[7, 8]),
    ];
    rank_constants(&mut rows, &[]);
    assert_eq!(rows[0].pair.old.start, "0x200", "a relative path is the workspace's");
    let mut rows = vec![flow(0x100, 10, 5), flow(0x200, 200, 10)];
    rows[0].pair = at("/rustc/abc/library/core/src/fmt/mod.rs:1", rows[0].pair.clone());
    rows[1].pair = at("src/main.rs:20", rows[1].pair.clone());
    rank_flow(&mut rows);
    assert_eq!(rows[0].pair.old.start, "0x200");
    let listed = |start: u64, location: Option<&str>, closest_score: u64| FunctionRow {
        range: Span::of(&(start..start + 0x40)),
        size: 0x40,
        location: location.map(str::to_owned),
        strings: 1,
        closest_score,
    };
    let mut rows =
        vec![listed(0x100, None, 0), listed(0x200, Some("/cargo/x.rs:1"), 0), listed(0x300, Some("src/a.rs:3"), 90)];
    rank(&mut rows);
    assert_eq!(rows[0].range.start, "0x300");
    // A function is shown with its own source even when code of a dependency, inlined into it,
    // comes first; without a location of its own, with the first outside the standard library.
    let inlined = [("/rustc/abc/library/core/src/option.rs", 1), ("/cargo/registry/dep-1.0.0/src/lib.rs", 5)];
    assert_eq!(location(&sig(0x100, 1, &inlined, &[])).as_deref(), Some("/cargo/registry/dep-1.0.0/src/lib.rs:5"));
    let with_own = [inlined[0], inlined[1], ("src/main.rs", 9)];
    assert_eq!(location(&sig(0x100, 1, &with_own, &[])).as_deref(), Some("src/main.rs:9"));
    // A build made on Windows names a dependency by a drive or a share.
    let windows =
        [(r"C:\Users\me\.cargo\registry\dep-1.0.0\src\lib.rs", 5), (r"\\host\src\dep.rs", 6), ("src\\main.rs", 9)];
    assert_eq!(location(&sig(0x100, 1, &windows, &[])).as_deref(), Some("src\\main.rs:9"));
    let paths = ["/a.rs", r"C:\a.rs", "d:/a.rs", r"\\host\a.rs", "src/a.rs", "src\\a.rs", "C:a.rs", "1:/a.rs"];
    let absolute: Vec<bool> = paths.iter().map(|p| absolute(p)).collect();
    assert_eq!(absolute, [true, true, true, true, false, false, false, false]);
}

#[test]
fn changes_functions_in_one_build_put_the_least_like_any_of_the_other_build_first() {
    // Three functions of each build share one location and stay unpaired: every function of OLD
    // scores the same against the first two of NEW, and lower against the third, which is much
    // larger and has no string. A fourth function of NEW is at a location OLD does not have.
    let at = |start: u64, size: u64, hash: u64, strings: &[u64]| FnSig {
        range: start..start + size,
        ..sig(start, hash, &[("src/a.rs", 10)], strings)
    };
    let old = [at(0x100, 0x40, 1, &[0xaa]), at(0x200, 0x40, 2, &[0xaa]), at(0x300, 0x40, 3, &[])];
    let new = [
        at(0x1100, 0x40, 11, &[0xaa]),
        at(0x1200, 0x40, 12, &[0xaa]),
        at(0x1300, 0x400, 13, &[]),
        sig(0x1400, 14, &[("src/b.rs", 7)], &[]),
    ];
    let found = pair(&old, &new);
    assert!(found.matched.is_empty(), "{found:?}");
    let (of_old, of_new) = found.closest(old.len(), new.len());
    assert!(of_new[0] == of_new[1] && of_new[0] > of_new[2] && of_new[2] > 0, "{of_new:?}");
    assert_eq!(of_new[3], 0, "nothing of OLD is at src/b.rs");
    assert!(of_old[0] == of_new[0] && of_old[2] < of_old[0], "{of_old:?} {of_new:?}");
    let (rows, bare) = unpaired(&new, &found.added, &of_new);
    let order: Vec<&str> = rows.iter().map(|r| r.range.start.as_str()).collect();
    assert_eq!((order, bare), (vec!["0x1400", "0x1300", "0x1100", "0x1200"], 0));
    let listed = |start: u64, size: u64, closest_score: u64| FunctionRow {
        range: Span::of(&(start..start + size)),
        size,
        location: None,
        strings: 1,
        closest_score,
    };
    let mut rows =
        vec![listed(0x10000, 0x90, 0), listed(0x900, 0x90, 0), listed(0x100, 0x900, 70), listed(0x200, 0x99, 0)];
    rank(&mut rows);
    let order: Vec<&str> = rows.iter().map(|r| r.range.start.as_str()).collect();
    assert_eq!(order, ["0x200", "0x900", "0x10000", "0x100"], "closest score, then size, then address");
}

/// An error table at `start` whose rows name `texts`; an empty text is a row naming none.
fn table(start: u64, texts: &[&str]) -> Enum {
    let rows = texts.iter().enumerate().map(|(index, text)| Row {
        index,
        template: (!text.is_empty()).then(|| (*text).to_owned()),
        placeholders: 0,
    });
    Enum {
        function: start..start + 0x100,
        table: start + 0x1000,
        form: Form::JumpTable,
        rows: rows.collect(),
        dropped: 0,
    }
}

#[test]
fn changes_errors_list_a_table_and_its_copies_once_and_a_shift_first() {
    let messages: Vec<String> = (0..10).map(|n| format!("message {n}")).collect();
    let mut all: Vec<&str> = messages.iter().map(String::as_str).collect();
    let mut dropped = all.clone();
    dropped.remove(2);
    // One row of the OLD enum names no message.
    all.push("");
    let others: Vec<String> = (0..8).map(|n| format!("other {n}")).collect();
    let other: Vec<&str> = others.iter().map(String::as_str).collect();
    let grown = [other.as_slice(), &["other new"]].concat();
    let mine = [table(0x100, &other), table(0x200, &all), table(0x300, &all)];
    let theirs = [table(0x1100, &grown), table(0x1200, &dropped), table(0x1300, &dropped)];
    let (rows, note) = compared(&mine, &theirs);
    let listed: Vec<(&str, &str, Option<i64>)> =
        rows.iter().map(|r| (r.old_function.start.as_str(), r.change, r.delta)).collect();
    let expected = [("0x200", "shifted", Some(-1)), ("0x200", "removed", None), ("0x100", "new", None)];
    assert_eq!(listed, expected, "{rows:#?}");
    assert_eq!(rows[0].new_function.start, "0x1200", "the first of the two copies in NEW");
    let unread = |old: usize, new: usize| {
        format!(
            "in the tables compared, rows naming no message that could be read: {old} of OLD, {new} of NEW (they \
             are not compared: a message listed as removed or new may be one the other build still has in such a \
             row, and a change in such a row is not listed)"
        )
    };
    let expected = format!(
        "of the 3 error tables of OLD: 1 repeat a table listed here with the same difference; {}",
        unread(1, 0)
    );
    assert_eq!(note, Some(expected));
    // A table with no row to list is not all read either: two copies of one table, each with a
    // row naming no message in both builds, say so once.
    let (rows, note) = compared(&[table(0x200, &all), table(0x300, &all)], &[table(0x1200, &all)]);
    assert!(rows.is_empty(), "{rows:#?}");
    assert_eq!(note, Some(unread(1, 1)));
    let (rows, note) = compared(&[table(0x100, &other)], &[table(0x1100, &other)]);
    assert_eq!((rows.len(), note), (0, None), "every row of the two tables was read");
    // Two NEW copies list the same rows, and the second reads one row fewer: that stays open.
    let unread_last = [other.as_slice(), &[""]].concat();
    let (rows, note) = compared(&[table(0x100, &other)], &[table(0x1100, &other), table(0x1200, &unread_last)]);
    assert_eq!((rows.len(), note), (0, Some(unread(0, 1))));
}

#[test]
fn changes_errors_say_where_a_reworded_message_cannot_be_told_from_a_removed_one() {
    let messages: Vec<String> = (0..10).map(|n| format!("message {n}")).collect();
    let all: Vec<&str> = messages.iter().map(String::as_str).collect();
    // Two messages of OLD stand where NEW has one other message: which of the two it was is open.
    let mut merged = all.clone();
    merged.splice(2..4, ["another message"]);
    let (rows, note) = compared(&[table(0x100, &all)], &[table(0x1100, &merged)]);
    let listed: Vec<&str> = rows.iter().map(|r| r.change).collect();
    assert_eq!(listed, ["shifted", "new", "removed", "removed"], "{rows:#?}");
    let expected = "in the tables listed, gaps where each build has a different number of unpaired messages: 1 \
                    (which message was reworded cannot be told there, so they are listed as removed and new)";
    assert_eq!(note.as_deref(), Some(expected));
}

#[test]
fn changes_errors_leave_out_a_table_with_no_counterpart_or_with_two_that_differ() {
    let messages: Vec<String> = (0..10).map(|n| format!("message {n}")).collect();
    let all: Vec<&str> = messages.iter().map(String::as_str).collect();
    let (mut first, mut last) = (all.clone(), all.clone());
    (first[0], last[9]) = ("reworded", "reworded too");
    let theirs = [table(0x1100, &first), table(0x1200, &last), table(0x1300, &all[..4])];
    let (rows, note) = compared(&[table(0x100, &all)], &theirs);
    assert_eq!(rows, [], "two tables of NEW share nine messages, each with another one reworded");
    let expected = "of the 1 error tables of OLD: 1 have several NEW tables sharing as many messages that differ \
                    from each other and are not compared";
    assert_eq!(note.as_deref(), Some(expected));
    let (rows, note) = compared(&[table(0x100, &all)], &[table(0x1300, &all[..4])]);
    assert_eq!(rows, []);
    let expected = "of the 1 error tables of OLD: 1 have no NEW table sharing at least half of their messages and \
                    are not compared";
    assert_eq!(note.as_deref(), Some(expected));
}

fn shape(instructions: usize, blocks: usize, constants: &[u64]) -> Shape {
    let set = constants.iter().copied().collect::<BTreeSet<u64>>();
    Shape { instructions, blocks, constants: set.clone(), immediates: set }
}

#[test]
fn changes_immediates_list_a_small_change_and_not_the_frame_or_a_pair_in_constants() {
    let with = |constants: &[u64], immediates: &[u64]| Shape {
        immediates: immediates.iter().copied().collect(),
        ..shape(20, 4, constants)
    };
    // A limit of 10 that becomes 20: no constant, the same shape, another immediate.
    let Some(Changed::Immediates(c)) = row(paired(0x10), &with(&[77], &[77, 10, 3]), &with(&[77], &[77, 20, 3])) else {
        panic!("a small immediate that changed is listed")
    };
    assert_eq!((c.constants_gone, c.constants_new), (vec![10], vec![20]));
    // Only the frame size changed: `Shape::of` leaves it out, so the immediates are equal.
    assert_eq!(row(paired(0x10), &with(&[77], &[77, 8]), &with(&[77], &[77, 8])), None);
    // A pair in constants is listed there, its small immediates with it, and nowhere else.
    let found = row(paired(0x10), &with(&[1000], &[1000, 10]), &with(&[1500], &[1500, 20]));
    assert!(matches!(found, Some(Changed::Constants(_))), "{found:?}");
}

fn paired(old: u64) -> Paired {
    let span = |at: u64| Span::of(&(at..at + 0x10));
    Paired {
        old: span(old),
        new: span(old + 0x1000),
        by: By::Evidence.words(),
        score: 200,
        low_score: false,
        location: None,
    }
}

#[test]
fn changes_shape_puts_a_pair_in_constants_or_control_flow_never_both() {
    let base = shape(20, 4, &[1000, 77]);
    assert_eq!(row(paired(0x10), &base, &base.clone()), None);
    let Some(Changed::Constants(c)) = row(paired(0x10), &base, &shape(20, 4, &[1500, 77])) else {
        panic!("same counts, other constants")
    };
    assert_eq!((c.constants_gone, c.constants_new), (vec![1000], vec![1500]));
    let Some(Changed::ControlFlow(f)) = row(paired(0x10), &base, &shape(23, 5, &[1500, 77])) else {
        panic!("other counts are control flow even when a constant changed too")
    };
    assert_eq!((f.block_delta, f.instruction_delta, f.constants_new), (1, 3, vec![1500]));
}

fn flow(old: u64, instructions: usize, delta: i64) -> FlowRow {
    let Some(Changed::ControlFlow(found)) = row(
        paired(old),
        &shape(instructions, 3, &[]),
        &shape(instructions.saturating_add_signed(isize::try_from(delta).unwrap_or(0)), 4, &[]),
    ) else {
        panic!("counts differ")
    };
    found
}

fn constant(old: u64, gone: &[u64], new: &[u64]) -> ConstantRow {
    ConstantRow { pair: paired(old), constants_gone: gone.to_vec(), constants_new: new.to_vec() }
}

#[test]
fn changes_ranking_puts_the_largest_relative_change_and_the_fewest_constants_first() {
    let mut rows = vec![flow(0x100, 200, 10), flow(0x200, 10, 5), flow(0x300, 40, -8)];
    rank_flow(&mut rows);
    let order: Vec<&str> = rows.iter().map(|r| r.pair.old.start.as_str()).collect();
    assert_eq!(order, ["0x200", "0x300", "0x100"], "5/10 before 8/40 before 10/200");
    let mut rows = vec![constant(0x100, &[1, 2], &[3]), constant(0x200, &[7], &[]), constant(0x300, &[4], &[5])];
    rank_constants(&mut rows, &[]);
    let order: Vec<&str> = rows.iter().map(|r| r.pair.old.start.as_str()).collect();
    assert_eq!(order, ["0x200", "0x300", "0x100"]);
    // An offset that moved in three functions says less than the limit that changed in one of them.
    let mut rows = vec![
        constant(0x100, &[0x1a8], &[0x1b0]),
        constant(0x200, &[0x1a8], &[0x1b0]),
        constant(0x300, &[0x1a8, 1000], &[0x1b0, 1500]),
    ];
    rank_constants(&mut rows, &[]);
    let order: Vec<&str> = rows.iter().map(|r| r.pair.old.start.as_str()).collect();
    assert_eq!(order, ["0x300", "0x100", "0x200"]);
    // The same limit also changed in two functions of the control flow section: it is as common
    // as the offset, and the rows with fewer constants come first.
    let mut elsewhere = [flow(0x400, 40, 4), flow(0x500, 40, 4)];
    for row in &mut elsewhere {
        (row.constants_gone, row.constants_new) = (vec![1000], vec![1500]);
    }
    rank_constants(&mut rows, &elsewhere);
    let order: Vec<&str> = rows.iter().map(|r| r.pair.old.start.as_str()).collect();
    assert_eq!(order, ["0x100", "0x200", "0x300"]);
}

#[test]
fn changes_errors_compare_tables_that_differ_only_in_rows_without_a_message() {
    let messages: Vec<String> = (0..10).map(|n| format!("message {n}")).collect();
    let all: Vec<&str> = messages.iter().map(String::as_str).collect();
    let mut dropped = all.clone();
    dropped.remove(2);
    // Two tables of NEW lost the same message; one of them has one more row, naming none. They
    // are one enum, and the note keeps the row the second could not read.
    let padded = [dropped.as_slice(), &[""]].concat();
    let (rows, note) = compared(&[table(0x100, &all)], &[table(0x1100, &dropped), table(0x1200, &padded)]);
    let listed: Vec<(&str, Option<i64>)> = rows.iter().map(|r| (r.change, r.delta)).collect();
    assert_eq!(listed, [("shifted", Some(-1)), ("removed", None)], "{rows:#?}");
    let note = note.unwrap_or_default();
    assert!(note.contains("could be read: 0 of OLD, 1 of NEW"), "{note}");
}

#[test]
fn changes_text_says_none_only_for_a_section_with_nothing_in_it() {
    let text = |title: &str, s: &Section<ConstantRow>| {
        let mut out = Vec::new();
        assert!(section(&mut out, title, s).is_ok(), "a write to a vector");
        String::from_utf8_lossy(&out).into_owned()
    };
    assert_eq!(text("constants", &Section::new(Vec::new(), 20, None)), "constants: none\n");
    // `--top 0` shows no row of a section that has one.
    let hidden = Section::new(vec![constant(0x100, &[], &[90])], 0, None);
    assert_eq!(text("constants", &hidden), "constants (1):\n  1 not shown (--top)\n");
    let mut counted = Section::new(Vec::new(), 20, None);
    counted.counted_only = Some(27);
    let expected = "removed functions: none listed\n  27 without a panic location or a string, counted only\n";
    assert_eq!(text("removed functions", &counted), expected);
    // A section with no row says so first, then what its comparison left out.
    let noted = Section::new(Vec::new(), 20, Some("three rows were not read".to_owned()));
    assert_eq!(text("constants", &noted), "constants: none\n  note: three rows were not read\n");
}

#[test]
fn changes_text_lines_name_six_constants_and_120_characters_of_a_message() {
    let row = constant(0x100, &[100, 200, 300, 400, 500, 600, 700, 800], &[1500]);
    let expected = "old 0x100..0x110  new 0x1100..0x1110  gone 100 (0x64), 200 (0xc8), 300 (0x12c), 400 (0x190), \
                    500 (0x1f4), 600 (0x258), and 2 more  new 1500 (0x5dc)";
    assert_eq!(row.line(), expected);
    let marked = ConstantRow { pair: Paired { by: By::Calls.words(), ..paired(0x100) }, ..constant(0x100, &[], &[90]) };
    let mark = format!("[by {}]", By::Calls.words());
    assert_eq!(mark, "[by calls]", "the words of pass 4");
    assert_eq!(marked.line(), format!("old 0x100..0x110  new 0x1100..0x1110  {mark}  gone none  new 90 (0x5a)"));
    let message = |template: &str| ErrorRow {
        old_function: Span::of(&(0x100..0x200)),
        new_function: Span::of(&(0x1100..0x1200)),
        change: "removed",
        old_index: Some("7".to_owned()),
        new_index: None,
        delta: None,
        old_template: Some(template.to_owned()),
        new_template: None,
    };
    assert_eq!(
        message("limit {} reached").line(),
        "old 0x100..0x200  new 0x1100..0x1200  removed message at 7: \"limit {} reached\""
    );
    let long = "é".repeat(130);
    let expected = format!(
        "old 0x100..0x200  new 0x1100..0x1200  removed message at 7: \"{}\"… (130 characters)",
        "é".repeat(120)
    );
    assert_eq!(message(&long).line(), expected);
}
