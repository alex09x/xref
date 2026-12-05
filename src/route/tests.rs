/*
 * XRef — route: tests of the grouping into enums and of the tie between a table and an enum
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

use iced_x86::Register;

use super::enums::{Enum, Listing, Reader, Writer, agree, enums, group};
use super::tables::{Tie, confidence, tie};
use crate::origin::dispatch::Tag;
use crate::schema::dispatch::Dispatch;

fn listing(names: &[&[&str]], index: usize) -> Listing {
    Listing { names: names.iter().map(|arm| arm.iter().map(|n| (*n).to_owned()).collect()).collect(), index }
}

/// A list of `len` names `v0`, `v1`, … with the names of `renamed` in place of theirs.
fn numbered(len: usize, renamed: &[(usize, &str)]) -> Listing {
    let name =
        |at: usize| renamed.iter().find(|(i, _)| *i == at).map_or_else(|| format!("v{at}"), |(_, n)| (*n).to_owned());
    Listing { names: (0..len).map(|at| vec![name(at)]).collect(), index: 0 }
}

fn reader(address: u64, names: &[&str], name: &str) -> Reader {
    let names: Vec<String> = names.iter().map(|n| (*n).to_owned()).collect();
    let position = names.iter().position(|n| n == name).unwrap_or_default();
    Reader { address, position, functions: vec![address + 1], names }
}

const fn tag(bias: u64, dataful: Option<u64>) -> Tag {
    Tag { width: 8, base: Register::RDI, displacement: 0, bias, dataful }
}

/// An enum of `variants` variants with one writer per tag of `tags`.
fn enum_with(variants: usize, tags: &[Option<Tag>]) -> Enum {
    let writers = tags
        .iter()
        .map(|tag| Writer { function: 0x1000, table: 0x2000, index: 2, tag: *tag, names: vec![Vec::new(); variants] })
        .collect();
    Enum { label: String::new(), variants, index: 2, writers, readers: Vec::new() }
}

#[test]
fn route_lists_agree_where_both_name_an_index() {
    let writer = listing(&[&["deposit"], &[], &["transfer", "from"]], 2);
    let array = listing(&[&["deposit"], &["withdraw"], &["transfer"]], 2);
    assert!(agree(&writer, &array));
    let other = listing(&[&["deposit"], &["withdraw"], &["close"]], 2);
    assert!(!agree(&writer, &other), "index 2 names differ");
    let elsewhere = listing(&[&["transfer"], &["withdraw"], &["deposit"]], 0);
    assert!(!agree(&array, &elsewhere), "the name has another index");
}

#[test]
fn route_a_longer_list_is_the_same_enum_only_when_its_extra_arms_name_nothing() {
    let array = listing(&[&["deposit"], &["withdraw"], &["transfer"]], 0);
    let padded = listing(&[&["deposit"], &["withdraw"], &["transfer"], &[], &[]], 0);
    assert!(agree(&array, &padded) && agree(&padded, &array));
    let three_more = listing(&[&["deposit"], &["withdraw"], &["transfer"], &[], &[], &[]], 0);
    assert!(!agree(&array, &three_more), "three arms past the last variant");
    // A second enum that starts with the same variants names its own after them.
    let superset = listing(&[&["deposit"], &["withdraw"], &["transfer"], &["close"]], 0);
    assert!(!agree(&array, &superset));
}

#[test]
fn route_one_index_in_sixteen_may_be_worded_differently() {
    let serialize = numbered(16, &[]);
    assert!(agree(&serialize, &numbered(16, &[(5, "five")])), "a Display wording one variant its own way");
    assert!(!agree(&serialize, &numbered(16, &[(5, "five"), (9, "nine")])));
    assert!(agree(&numbered(32, &[]), &numbered(32, &[(5, "five"), (9, "nine")])));
    assert!(!agree(&numbered(15, &[]), &numbered(15, &[(5, "five")])), "a short enum has no index to spare");
}

#[test]
fn route_groups_lists_into_enums_by_length_and_names() {
    let action = listing(&[&["deposit"], &["freeze"], &["audit"], &["ping"]], 1);
    let action_writer = listing(&[&["deposit"], &[], &["audit"], &["ping"]], 1);
    let admin = listing(&[&["grant"], &["freeze"], &["audit"], &["rotate"], &["shutdown"]], 1);
    let roots = group(&[action_writer, action.clone(), admin, action], 1);
    assert_eq!(roots, vec![0, 0, 2, 0], "the writer first, then the arrays");
}

#[test]
fn route_two_arrays_holding_a_name_are_two_enums_with_their_own_index() {
    let found = enums(
        Vec::new(),
        vec![
            reader(0x100, &["deposit", "freeze", "audit", "ping"], "audit"),
            reader(0x200, &["grant", "revoke", "freeze", "audit", "rotate", "shutdown"], "audit"),
        ],
    );
    let shape: Vec<(usize, usize, &str)> = found.iter().map(|e| (e.variants, e.index, e.label.as_str())).collect();
    assert_eq!(shape, vec![(4, 2, "{deposit|freeze|audit|…}"), (6, 3, "{grant|revoke|freeze|…}")]);
}

/// A writer of the names `v0`, `v1`, … at `function`, with the name `v1` at index 1.
fn numbered_writer(function: u64, names: usize) -> Writer {
    Writer {
        function,
        table: function + 0x100,
        index: 1,
        tag: None,
        names: (0..names).map(|at| vec![format!("v{at}")]).collect(),
    }
}

/// An array of the names `v0`, `v1`, … at `address`.
fn numbered_reader(address: u64, names: usize) -> Reader {
    let names: Vec<String> = (0..names).map(|at| format!("v{at}")).collect();
    Reader { address, position: 1, functions: vec![address + 1], names }
}

#[test]
fn route_a_writer_one_arm_short_of_the_only_array_that_continues_it_is_the_same_enum() {
    // The table of a `Serialize` that leaves its last variant to a branch before the table.
    let found = enums(vec![numbered_writer(0x1000, 13)], vec![numbered_reader(0x100, 14)]);
    let shape: Vec<(usize, usize, usize)> =
        found.iter().map(|e| (e.variants, e.writers.len(), e.readers.len())).collect();
    assert_eq!(shape, vec![(14, 1, 1)]);
    // An array that leaves out a last variant nothing reads.
    let found = enums(vec![numbered_writer(0x1000, 14), numbered_writer(0x2000, 14)], vec![numbered_reader(0x100, 13)]);
    let shape: Vec<(usize, usize, usize)> =
        found.iter().map(|e| (e.variants, e.writers.len(), e.readers.len())).collect();
    assert_eq!(shape, vec![(14, 2, 1)]);
    // Three names more is another enum.
    assert_eq!(enums(vec![numbered_writer(0x1000, 13)], vec![numbered_reader(0x100, 16)]).len(), 2);
}

#[test]
fn route_an_enum_that_starts_like_another_keeps_its_own_lists() {
    // Two versions of an enum, each with its array: the writer as long as the first belongs to it.
    let found = enums(vec![numbered_writer(0x1000, 16)], vec![numbered_reader(0x100, 16), numbered_reader(0x200, 18)]);
    let shape: Vec<(usize, usize, usize)> =
        found.iter().map(|e| (e.variants, e.writers.len(), e.readers.len())).collect();
    assert_eq!(shape, vec![(16, 1, 1), (18, 0, 1)]);
    // A writer two arrays continue is given to neither.
    let found = enums(vec![numbered_writer(0x1000, 15)], vec![numbered_reader(0x100, 16), numbered_reader(0x200, 17)]);
    assert_eq!(found.len(), 3);
    // Two arrays one writer continues stay apart too, whichever comes first.
    for lengths in [(16, 17), (17, 16)] {
        let arrays = vec![numbered_reader(0x100, lengths.0), numbered_reader(0x200, lengths.1)];
        assert_eq!(enums(vec![numbered_writer(0x1000, 18)], arrays).len(), 3, "{lengths:?}");
    }
}

#[test]
fn route_an_enum_has_the_variants_its_lists_name() {
    let writer = |function: u64, arms: usize| Writer {
        function,
        table: function + 0x100,
        index: 1,
        tag: None,
        names: (0..arms).map(|at| if at < 3 { vec![format!("v{at}")] } else { Vec::new() }).collect(),
    };
    let found = enums(vec![writer(0x1000, 4), writer(0x2000, 3)], vec![reader(0x100, &["v0", "v1", "v2"], "v1")]);
    assert_eq!(found.len(), 1);
    assert_eq!((found[0].variants, found[0].index, found[0].writers.len(), found[0].readers.len()), (3, 1, 2, 1));
}

#[test]
fn route_a_table_is_tied_by_the_encoding_of_its_tag_when_both_sides_have_one() {
    let niche = tag(0x8000_0000_0000_0000, Some(17));
    let of = enum_with(20, &[None, Some(niche)]);
    assert_eq!(tie(&of, 20, Some(&niche)), Some(Tie::NicheTag));
    assert_eq!(tie(&of, 19, Some(&niche)), Some(Tie::NicheTag), "the encoding ties it, whatever the arm count");
    // Another bias, another variant holding the payload, the plain index: another type.
    assert_eq!(tie(&of, 20, Some(&tag(0x8000_0000_0000_0001, Some(17)))), None);
    assert_eq!(tie(&of, 20, Some(&tag(0x8000_0000_0000_0000, Some(3)))), None);
    assert_eq!(tie(&of, 20, Some(&tag(0, None))), None);
    // A one-byte load of the same tag compares in the byte both have.
    let byte = Tag { width: 1, base: Register::RSI, displacement: 8, bias: 8, dataful: Some(15) };
    assert_eq!(tie(&enum_with(16, &[Some(tag(8, Some(15)))]), 17, Some(&byte)), Some(Tie::NicheTag));
    let plain = enum_with(6, &[Some(tag(0, None))]);
    assert_eq!(tie(&plain, 6, Some(&tag(0, None))), Some(Tie::PlainTag));
}

#[test]
fn route_without_a_tag_to_compare_a_table_is_tied_by_as_many_arms() {
    let niche = tag(0x87, Some(18));
    let array_only = Enum {
        label: String::new(),
        variants: 4,
        index: 2,
        writers: Vec::new(),
        readers: vec![reader(0x100, &["a", "b", "c", "d"], "c")],
    };
    assert_eq!(tie(&array_only, 4, None), Some(Tie::ArmCount));
    assert_eq!(tie(&array_only, 4, Some(&niche)), Some(Tie::ArmCount), "no writer's tag to compare with");
    assert_eq!(tie(&array_only, 5, None), None);
    let written = enum_with(4, &[Some(niche)]);
    assert_eq!(tie(&written, 4, None), Some(Tie::ArmCount), "the table's tag load was not found");
    assert_eq!(tie(&written, 5, None), None);
}

#[test]
fn route_distinct_handlers_count_variants_with_a_call_no_other_variant_reaches() {
    // Arms 0xa0, 0xb0 and 0xc0, and 0xd0 that fills the table out. `0x10` is called by the first
    // arm alone; `0x20` by the first from its own code and again in code the second shares;
    // `0x30` by the third and by the filler, each from its own code.
    let dispatch = Dispatch {
        table: 0x900,
        before: Vec::new(),
        calls: Vec::new(),
        arms: vec![0xa0, 0xb0, 0xc0, 0xd0],
        leaving: vec![
            (0x10, vec![0xa0]),
            (0x20, vec![0xa0]),
            (0x20, vec![0xa0, 0xb0]),
            (0x30, vec![0xc0]),
            (0x30, vec![0xd0]),
        ],
    };
    assert_eq!(dispatch.calls_within(3), vec![vec![0x10, 0x20], vec![], vec![0x30]], "by call site");
    assert_eq!(dispatch.distinct_within(3), 2, "the filler is no variant and takes nothing from the third");
    assert_eq!(dispatch.distinct_within(4), 1, "as a variant it shares `0x30` with the third");
    // Two variants with one arm share whatever it calls.
    let shared = Dispatch { arms: vec![0xa0, 0xa0], leaving: vec![(0x10, vec![0xa0])], ..dispatch };
    assert_eq!((shared.calls_within(2), shared.distinct_within(2)), (vec![vec![], vec![]], 0));
}

#[test]
fn route_a_writer_that_fits_two_enums_is_given_to_neither() {
    // The writer names nothing at the one index the two arrays differ in.
    let writer = Writer {
        function: 0x1000,
        table: 0x1100,
        index: 0,
        tag: None,
        names: vec![vec!["open".to_owned()], Vec::new(), vec!["close".to_owned()]],
    };
    let arrays =
        vec![reader(0x100, &["open", "debit", "close"], "open"), reader(0x200, &["open", "credit", "close"], "open")];
    let found = enums(vec![writer], arrays);
    let shape: Vec<(usize, usize)> = found.iter().map(|e| (e.writers.len(), e.readers.len())).collect();
    assert_eq!(shape, vec![(1, 0), (0, 1), (0, 1)]);
}

#[test]
fn route_a_second_wording_of_one_index_joins_the_names_the_group_has() {
    // A `Display` and a `Debug`, each wording another index its own way, next to the array.
    let display = Writer { names: numbered(16, &[(5, "five")]).names, ..numbered_writer(0x1000, 16) };
    let debug = Writer { names: numbered(16, &[(9, "nine")]).names, ..numbered_writer(0x2000, 16) };
    let found = enums(vec![display, debug], vec![numbered_reader(0x100, 16)]);
    let shape: Vec<(usize, usize, usize)> =
        found.iter().map(|e| (e.variants, e.writers.len(), e.readers.len())).collect();
    assert_eq!(shape, vec![(16, 2, 1)]);
}

#[test]
fn route_confidence_needs_the_enums_own_tag_and_half_the_variants_for_high() {
    assert_eq!(confidence(Tie::NicheTag, 10, 20), ("high", None));
    let (tier, reason) = confidence(Tie::PlainTag, 20, 20);
    assert_eq!(tier, "medium");
    assert!(reason.is_some_and(|r| r.contains("plain index")));
    let (tier, reason) = confidence(Tie::ArmCount, 20, 20);
    assert_eq!(tier, "medium");
    assert!(reason.is_some_and(|r| r.contains("number of arms")));
    let (tier, reason) = confidence(Tie::NicheTag, 3, 20);
    assert_eq!(tier, "low");
    assert!(reason.is_some_and(|r| r.contains("only 3 of 20")));
    assert_eq!(confidence(Tie::ArmCount, 1, 20).0, "low");
}
