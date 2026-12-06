/*
 * XRef — `changes`: unit tests of the lines a panic location moved to
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

use super::sig;
use crate::changes::lines::{Lines, Moved, Place};
use crate::changes::pairing::pair;
use crate::matching::FnSig;

/// A function at `start` that refers to `lines` of `src/a.rs`.
fn at(start: u64, hash: u64, lines: &[u32]) -> FnSig {
    let locs: Vec<(&str, u32)> = lines.iter().map(|&line| ("src/a.rs", line)).collect();
    sig(start, hash, &locs, &[])
}

/// `lines` of `src/a.rs` as locations.
fn located(lines: &[u32]) -> Vec<(String, u32)> {
    lines.iter().map(|&line| ("src/a.rs".to_owned(), line)).collect()
}

#[test]
fn changes_lines_of_unchanged_functions_place_a_moved_location() {
    // Two functions with the same code: four lines were added between lines 10 and 20. The
    // changed function panics at line 30 in OLD and at 34 in NEW; another one at 15, in the edit.
    let old = [at(0x100, 7, &[10, 20]), at(0x200, 8, &[40]), at(0x300, 1, &[30]), at(0x400, 2, &[15])];
    let new = [at(0x1100, 7, &[10, 24]), at(0x1200, 8, &[44]), at(0x1300, 11, &[34]), at(0x1400, 12, &[17])];
    let lines = Lines::read(&old, &new, &[(0, 0), (1, 1)]);
    let placed: Vec<Place> = [10, 20, 30, 50, 5].iter().map(|&line| lines.place("src/a.rs", line)).collect();
    assert_eq!(placed, [Place::At(10), Place::At(24), Place::At(34), Place::At(54), Place::At(5)]);
    assert_eq!(lines.place("src/a.rs", 15), Place::Either(15, 19), "15 lies where the lines moved");
    assert_eq!(lines.place("src/b.rs", 30), Place::Unseen);
    let found = pair(&old, &new);
    let pairs: Vec<(usize, usize)> = found.matched.iter().map(|p| (p.old, p.new)).collect();
    assert_eq!(pairs, [(2, 2)], "{found:?}");
    assert_eq!((found.removed, found.added), (vec![3], vec![3]), "17 is neither 15 nor 19");
}

#[test]
fn changes_lines_try_a_location_between_two_shifts_at_both() {
    // Lines 10 and 20 are seen at 10 and 24, so the edit lies between them. The changed function
    // refers to line 16: under the edit it is still 16, over it 20. NEW has it at 20.
    let old = [at(0x100, 7, &[10, 20]), at(0x200, 1, &[16])];
    let new = [at(0x1100, 7, &[10, 24]), at(0x1200, 11, &[20])];
    let lines = Lines::read(&old, &new, &[(0, 0)]);
    let moved = lines.rewrite(&old[1]);
    assert!(moved.sig.locs.is_empty(), "no line of it is known for certain");
    assert_eq!(moved.either, [("src/a.rs".to_owned(), 16, 20)]);
    // It is one location in a score: at the line the candidate has, and once when it has both.
    assert_eq!(moved.against(&new[1]).locs, located(&[20]));
    assert_eq!(moved.against(&at(0x1300, 12, &[16, 20])).locs, located(&[16]));
    assert_eq!(moved.against(&at(0x1300, 12, &[])).locs, located(&[16]));
    let found = pair(&old, &new);
    let pairs: Vec<(usize, usize)> = found.matched.iter().map(|p| (p.old, p.new)).collect();
    assert_eq!(pairs, [(1, 1)], "{found:?}");
    // 100 and 110 are both seen at 110: two locations that end at one line are one location.
    let old = [at(0x100, 7, &[100]), at(0x200, 8, &[110])];
    let new = [at(0x1100, 7, &[110]), at(0x1200, 8, &[110])];
    let lines = Lines::read(&old, &new, &[(0, 0), (1, 1)]);
    assert_eq!(lines.rewrite(&at(0x300, 1, &[100, 110])).sig.locs, located(&[110]));
    // Of two lines as near to the candidate, the one the function does not hold yet counts.
    let moved = Moved { sig: at(0x200, 1, &[110]), either: vec![("src/a.rs".to_owned(), 110, 100)] };
    assert_eq!(moved.against(&at(0x1200, 2, &[100, 110])).locs, located(&[110, 100]));
}

#[test]
fn changes_lines_keep_the_one_line_a_location_can_be_at() {
    // 80 lines were deleted between lines 10 and 100: seen at 10 and 20. Line 15 moved as far as
    // line 10 did, or it was deleted: as far as line 100 it cannot have moved.
    let old = [at(0x100, 7, &[10, 100])];
    let new = [at(0x1100, 7, &[10, 20])];
    let lines = Lines::read(&old, &new, &[(0, 0)]);
    // Line 80 moved as far would be line 0, and line 81 line 1.
    let placed: Vec<Place> = [15, 80, 81].iter().map(|&line| lines.place("src/a.rs", line)).collect();
    assert_eq!(placed, [Place::At(15), Place::At(80), Place::Either(81, 1)]);
}

#[test]
fn changes_lines_leave_out_a_line_placed_twice_and_those_next_to_it_and_read_no_copies() {
    // Line 100 is placed at 110 and at 120: it is not known, and neither is a line it borders.
    let old = [at(0x100, 7, &[90]), at(0x200, 8, &[100]), at(0x300, 9, &[100])];
    let new = [at(0x1100, 7, &[100]), at(0x1200, 8, &[110]), at(0x1300, 9, &[120])];
    let lines = Lines::read(&old, &new, &[(0, 0), (1, 1), (2, 2)]);
    let placed: Vec<Place> = [80, 90, 95, 100, 105].iter().map(|&line| lines.place("src/a.rs", line)).collect();
    assert_eq!(placed, [Place::At(90), Place::At(100), Place::Lost, Place::Lost, Place::Lost]);
    // A function that refers to them keeps no location for them: at 100 it would be NEW's 100.
    let moved = lines.rewrite(&at(0x400, 1, &[90, 100, 105]));
    assert!(moved.either.is_empty(), "{:?}", moved.either);
    assert_eq!(moved.sig.locs, located(&[100]));
    // Copies of one code may be paired across, so they say nothing about the lines.
    let old = [at(0x100, 7, &[10]), at(0x200, 7, &[20])];
    let new = [at(0x1100, 7, &[11]), at(0x1200, 7, &[21])];
    assert_eq!(Lines::read(&old, &new, &[(0, 0), (1, 1)]).place("src/a.rs", 10), Place::Unseen);
    // A function lists a location once. Four instructions refer to lines 10, 10, 20, 30 in OLD
    // and to 11, 21, 31, 31 in NEW: the second location of the two lists is not one line.
    let old = [FnSig { loc_order: 1, ..at(0x100, 7, &[10, 20, 30]) }];
    let new = [FnSig { loc_order: 2, ..at(0x1100, 7, &[11, 21, 31]) }];
    assert_eq!(Lines::read(&old, &new, &[(0, 0)]).place("src/a.rs", 20), Place::Unseen);
    let new = [FnSig { loc_order: 1, ..at(0x1100, 7, &[11, 21, 31]) }];
    assert_eq!(Lines::read(&old, &new, &[(0, 0)]).place("src/a.rs", 20), Place::At(21));
}
