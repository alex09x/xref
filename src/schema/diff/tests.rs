/*
 * XRef — serde type shapes: tests of the diff between two builds
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

use super::*;
use crate::schema::model::{Field, Payload, Presence, Variant};
use crate::schema::value::Value;

fn field(index: usize, name: &str, in_sequence: Presence) -> Field {
    Field {
        index,
        name: Some(name.to_owned()),
        in_sequence,
        in_map: in_sequence,
        skipped_on_serialize: None,
        value: None,
        read_by: Vec::new(),
    }
}

fn variant(index: usize, name: &str) -> Variant {
    Variant::new(Some(index), Some(name.to_owned()), None, Payload::UnitOrNewtype)
}

fn enum_of(name: &str, variants: Vec<Variant>) -> Type {
    let mut found = Type::new(Kind::Enum, name);
    found.variants = variants;
    found
}

#[test]
fn schema_diff_reports_an_added_field_and_an_added_variant_only() {
    let mut order = Type::new(Kind::Struct, "Order");
    order.fields = vec![field(0, "id", Presence::Required), field(1, "note", Presence::Optional)];
    let mut action = Type::new(Kind::Enum, "Action");
    action.variants = vec![variant(0, "open"), variant(1, "close")];
    let (mut wider, mut longer) = (order.clone(), action.clone());
    wider.fields.push(field(2, "tag", Presence::Optional));
    longer.variants.push(variant(2, "halt"));
    let changes = diff(&[&order, &action], &[&wider, &longer]);
    let lines: Vec<String> = changes.iter().map(|change| format!("{} {}", change.name, change.line())).collect();
    assert_eq!(
        lines,
        [
            "Order field added (only in other): [2] tag: sequence optional, map optional",
            "Action variant added (only in other): [2] halt: unit or newtype",
        ]
    );
    assert_eq!(diff(&[&order, &action], &[&order, &action]), Vec::<Change>::new());
}

#[test]
fn schema_diff_reports_changed_presence_and_whole_types() {
    let mut order = Type::new(Kind::Struct, "Order");
    order.fields = vec![field(0, "id", Presence::Required)];
    let mut relaxed = order.clone();
    relaxed.fields[0].in_sequence = Presence::Optional;
    let extra = Type::new(Kind::Struct, "Extra");
    let changes = diff(&[&order], &[&relaxed, &extra]);
    assert_eq!(changes.iter().map(|change| change.what).collect::<Vec<_>>(), ["field_changed", "type_added"]);
    assert_eq!(changes[0].this.as_deref(), Some("[0] id: sequence required, map required"));
    assert_eq!(changes[0].other.as_deref(), Some("[0] id: sequence optional, map required"));
}

#[test]
fn schema_diff_pairs_enums_without_a_rust_name_by_their_variants() {
    let listed = |names: &[&str]| {
        let owned: Vec<String> = names.iter().map(|name| (*name).to_owned()).collect();
        let variants = names.iter().enumerate().map(|(at, name)| variant(at, name)).collect();
        enum_of(&crate::schema::enums::unnamed(&owned), variants)
    };
    let (this, other) = (listed(&["open", "close", "halt"]), listed(&["start", "open", "close", "halt"]));
    let changes = diff(&[&this], &[&other]);
    let kinds: Vec<&str> = changes.iter().map(|change| change.what).collect();
    assert_eq!(kinds, ["variants_renumbered", "variant_added"]);
    assert_eq!(changes[0].this.as_deref(), Some("3 variants, [0] open .. [2] halt"));
    assert_eq!(changes[0].other.as_deref(), Some("[1] open .. [3] halt"));
    // An enum that did not change keeps its twin, whichever enum is looked at first: the one
    // before it lost two variants and shares as many names with it as with its own twin.
    let (shrunk, kept) = (listed(&["a", "b", "c"]), listed(&["a", "b", "d", "e"]));
    let changes = diff(&[&shrunk, &kept], &[&listed(&["c"]), &kept]);
    assert!(changes.iter().all(|change| change.name == shrunk.name), "{changes:?}");
    // The Rust name one build lost: the same list is the same enum, and nothing changed.
    let mut named = Type::new(Kind::Enum, "Action");
    named.variants.clone_from(&kept.variants);
    named.tagging = Some(Tagging::Internal { tag: Some("type".to_owned()) });
    assert_eq!(diff(&[&named], &[&kept]), []);
    assert_eq!(diff(&[&kept], &[&named]), []);
}

#[test]
fn schema_diff_summarizes_variants_that_only_moved_after_a_removal() {
    let this = enum_of("Action", vec![variant(0, "gone"), variant(1, "open"), variant(2, "close")]);
    let other = enum_of("Action", vec![variant(0, "open"), variant(1, "close")]);
    let changes = diff(&[&this], &[&other]);
    let kinds: Vec<&str> = changes.iter().map(|change| change.what).collect();
    assert_eq!(kinds, ["variants_renumbered", "variant_removed"]);
    assert_eq!(
        changes[0].line(),
        "variants renumbered: this 2 variants, [1] open .. [2] close | other [0] open .. [1] close"
    );
    let one = enum_of("Action", vec![variant(0, "gone"), variant(1, "open")]);
    let single = diff(&[&one], &[&enum_of("Action", vec![variant(0, "open")])]);
    assert_eq!(single[0].this.as_deref(), Some("1 variant, [1] open"));
    assert_eq!(single[0].other.as_deref(), Some("[0] open"));
}

/// #424: a variant renamed to a short key shows its Rust identifier next to the key; one whose
/// key only changes case or `_` from the identifier does not.
#[test]
fn schema_diff_names_the_rust_variant_behind_a_short_key() {
    let this = enum_of("Vote", vec![variant(0, "a")]);
    let mut added =
        Variant::new(Some(1), Some("b".to_owned()), Some("Freeze".to_owned()), Payload::Struct { fields: Some(2) });
    let plain = Variant::new(Some(2), Some("set_fee".to_owned()), Some("SetFee".to_owned()), Payload::UnitOrNewtype);
    let other = enum_of("Vote", vec![variant(0, "a"), added.clone(), plain]);
    let lines: Vec<String> = diff(&[&this], &[&other]).iter().map(Change::line).collect();
    assert_eq!(
        lines,
        [
            "variant added (only in other): [1] b (Freeze): struct, 2 fields",
            "variant added (only in other): [2] set_fee: unit or newtype",
        ]
    );
    added.ident = None;
    assert_eq!(crate::schema::render::variant_line(&added), "[1] b: struct, 2 fields");
}

#[test]
fn schema_diff_keeps_a_variant_changed_beyond_its_index() {
    let this = enum_of("Action", vec![variant(0, "gone"), variant(1, "open"), variant(2, "close")]);
    let wider = Variant::new(Some(1), Some("close".to_owned()), None, Payload::Tuple { elements: Some(2) });
    let other = enum_of("Action", vec![variant(0, "open"), wider]);
    let changes = diff(&[&this], &[&other]);
    let kinds: Vec<&str> = changes.iter().map(|change| change.what).collect();
    assert_eq!(kinds, ["variants_renumbered", "variant_removed", "variant_changed"]);
    assert_eq!(changes[0].this.as_deref(), Some("1 variant, [1] open"));
    assert!(changes[2].this.as_deref().is_some_and(|line| line.starts_with("[2] close")));
}

/// A value one build does not show is no change, nor is one shown in part. Another width is.
#[test]
fn schema_diff_reports_another_value_and_no_unread_one() {
    let holding = |values: [Option<Value>; 3]| {
        let mut order = Type::new(Kind::Struct, "Order");
        for (index, value) in values.into_iter().enumerate() {
            order.fields.push(Field { value, ..field(index, ["id", "size", "tags"][index], Presence::Required) });
        }
        order
    };
    let list = |of: Vec<Value>| Value { of, ..Value::new("seq") };
    let this = holding([Some(Value::new("u32")), Some(Value::new("u64")), Some(list(vec![Value::new("string")]))]);
    let other = holding([Some(Value::new("u64")), None, Some(list(Vec::new()))]);
    let lines: Vec<String> = diff(&[&this], &[&other]).iter().map(Change::line).collect();
    assert_eq!(
        lines,
        [
            "field changed: this [0] id: u32, sequence required, map required | other [0] id: u64, sequence required, map required"
        ]
    );
}
