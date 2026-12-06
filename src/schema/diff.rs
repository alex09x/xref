/*
 * XRef — serde type shapes: what differs between the types of two builds
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! The two sides are `this` (the binary given with `--bin`) and `other` (the one given with
//! `--diff`). Types are paired by name; an enum whose Rust name the binary does not hold is
//! paired with the one sharing most of its variant names.

use std::collections::{BTreeSet, HashMap};

use serde::Serialize;

use super::model::{Field, Kind, Tagging, Type, Unplaced, Variant};
use super::render::{field_line, heading, unplaced_line, variant_line};

/// One difference.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Change {
    /// The type, by its name on the side that has it.
    #[serde(rename = "type")]
    pub name: String,
    pub kind: Kind,
    /// Which kind of difference: `field_added`, `variant_changed`, `type_removed`, ...
    #[serde(rename = "change")]
    pub what: &'static str,
    /// What `this` holds; absent when only `other` has it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub this: Option<String>,
    /// What `other` holds; absent when only `this` has it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub other: Option<String>,
}

impl Change {
    /// The change in words.
    pub fn line(&self) -> String {
        let what = self.what.replace('_', " ");
        match (&self.this, &self.other) {
            (Some(this), Some(other)) => format!("{what}: this {this} | other {other}"),
            (Some(this), None) => format!("{what} (only in this): {this}"),
            (None, Some(other)) => format!("{what} (only in other): {other}"),
            (None, None) => what,
        }
    }
}

/// Compared parts of a type: `(key, description)` pairs.
type Parts = Vec<(String, String)>;

fn field_key(field: &Field) -> String {
    field.name.clone().unwrap_or_else(|| format!("#{}", field.index))
}

fn variant_key(variant: &Variant) -> String {
    let key = variant.name.clone().or_else(|| variant.ident.clone());
    key.unwrap_or_else(|| format!("#{}", variant.index.unwrap_or(usize::MAX)))
}

/// The fields and the variants of `found`, as compared parts. A fact read in one build only is no
/// change: whether the serializer writes a field, and what the visitors a variant's arm reaches
/// expect, are shown for a field or a variant `other` has too only when `other` reads them.
fn parts(found: &Type, other: &Type) -> (Parts, Parts) {
    let named = matches!(found.kind, Kind::Struct | Kind::StructVariant);
    let written: HashMap<String, bool> = (other.fields.iter())
        .map(|field| (field_key(field), field.skipped_on_serialize.is_some()))
        .chain(other.unplaced.iter().map(|field| (field.name.clone(), field.skipped_on_serialize.is_some())))
        .collect();
    let unread = |key: &String| written.get(key) == Some(&false);
    let mut fields: Parts = found
        .fields
        .iter()
        .map(|field| {
            let key = field_key(field);
            let skipped_on_serialize = field.skipped_on_serialize.filter(|_| !unread(&key));
            (key, field_line(&Field { skipped_on_serialize, ..field.clone() }, named))
        })
        .collect();
    fields.extend(found.unplaced.iter().map(|field| {
        let skipped_on_serialize = field.skipped_on_serialize.filter(|_| !unread(&field.name));
        (field.name.clone(), unplaced_line(&Unplaced { skipped_on_serialize, ..field.clone() }))
    }));
    let expecting: HashMap<String, bool> =
        other.variants.iter().map(|variant| (variant_key(variant), !variant.expects.is_empty())).collect();
    let variants = found
        .variants
        .iter()
        .map(|variant| {
            let key = variant_key(variant);
            let shown = if expecting.get(&key) == Some(&false) {
                Variant { expects: Vec::new(), ..variant.clone() }
            } else {
                variant.clone()
            };
            (key, variant_line(&shown))
        })
        .collect();
    (fields, variants)
}

fn compare(what: [&'static str; 3], this: &Parts, other: &Parts, found: &Type, into: &mut Vec<Change>) {
    let change = |what, this: Option<&String>, other: Option<&String>| Change {
        name: found.name.clone(),
        kind: found.kind,
        what,
        this: this.cloned(),
        other: other.cloned(),
    };
    for (key, mine) in this {
        match other.iter().find(|(theirs, _)| theirs == key) {
            None => into.push(change(what[1], Some(mine), None)),
            Some((_, theirs)) if theirs != mine => into.push(change(what[2], Some(mine), Some(theirs))),
            Some(_) => {}
        }
    }
    for (key, theirs) in other {
        if !this.iter().any(|(mine, _)| mine == key) {
            into.push(change(what[0], None, Some(theirs)));
        }
    }
}

/// Whether `found` is an enum the binary does not name: it is shown by its first variants.
fn unnamed(found: &Type) -> bool {
    found.kind == Kind::Enum && found.name.starts_with('{')
}

fn pair(this: &Type, other: &Type, into: &mut Vec<Change>) {
    let label = |found: &Type| found.kind.label().to_owned();
    let change = |what, mine: String, theirs: String| Change {
        name: this.name.clone(),
        kind: this.kind,
        what,
        this: Some(mine),
        other: Some(theirs),
    };
    if this.kind != other.kind {
        into.push(change("kind_changed", label(this), label(other)));
    }
    // An enum whose Rust name one build lost has lost its tagging text with it: nothing to compare.
    if this.tagging != other.tagging && unnamed(this) == unnamed(other) {
        let tagging = |found: &Type| found.tagging.as_ref().map_or_else(|| "none".to_owned(), Tagging::label);
        into.push(change("tagging_changed", tagging(this), tagging(other)));
    }
    let ((my_fields, my_variants), (their_fields, their_variants)) = (parts(this, other), parts(other, this));
    compare(["field_added", "field_removed", "field_changed"], &my_fields, &their_fields, this, into);
    compare(["variant_added", "variant_removed", "variant_changed"], &my_variants, &their_variants, this, into);
}

/// Variant names two enums share.
fn shared(this: &Type, other: &Type) -> usize {
    let names =
        |found: &Type| found.variants.iter().filter_map(|variant| variant.name.clone()).collect::<BTreeSet<_>>();
    names(this).intersection(&names(other)).count()
}

/// The wire names of the variants of `found`, in order.
fn names(found: &Type) -> Vec<Option<&str>> {
    found.variants.iter().map(|variant| variant.name.as_deref()).collect()
}

/// For each type of `this`, the type of `other` it is compared with.
///
/// A type with a Rust name is paired by that name. The enums left over are paired by their
/// variant names, an identical list first and then the most names shared: two enums without a
/// Rust name when they share at least half of the names of the smaller one, and an enum named in
/// one build only when the lists are identical.
fn twins(this: &[&Type], other: &[&Type]) -> Vec<Option<usize>> {
    let mut twin: Vec<Option<usize>> = vec![None; this.len()];
    let mut taken = vec![false; other.len()];
    let mut by_name: HashMap<&str, Vec<usize>> = HashMap::new();
    for (at, theirs) in other.iter().enumerate() {
        by_name.entry(theirs.name.as_str()).or_default().push(at);
    }
    for (at, mine) in this.iter().enumerate().filter(|(_, mine)| !unnamed(mine)) {
        let same: Vec<usize> =
            by_name.get(mine.name.as_str()).into_iter().flatten().copied().filter(|at| !taken[*at]).collect();
        twin[at] = same.iter().find(|at| other[**at].kind == mine.kind).or_else(|| same.first()).copied();
        if let Some(theirs) = twin[at] {
            taken[theirs] = true;
        }
    }
    let is_enum = |found: &Type| found.kind == Kind::Enum && !found.variants.is_empty();
    // `(not identical, names not shared, mine, theirs)`: the best pair sorts first.
    let mut close: Vec<(bool, usize, usize, usize)> = Vec::new();
    for (mine, of) in this.iter().enumerate().filter(|(at, of)| twin[*at].is_none() && is_enum(of)) {
        for (theirs, with) in other.iter().enumerate().filter(|(at, with)| !taken[*at] && is_enum(with)) {
            let identical = names(of) == names(with);
            let both = shared(of, with);
            let most = of.variants.len().min(with.variants.len());
            let alike = unnamed(of) && unnamed(with) && both * 2 >= most;
            if (identical && (unnamed(of) || unnamed(with))) || alike {
                close.push((!identical, usize::MAX - both, mine, theirs));
            }
        }
    }
    close.sort_unstable();
    for (_, _, mine, theirs) in close {
        if twin[mine].is_none() && !taken[theirs] {
            twin[mine] = Some(theirs);
            taken[theirs] = true;
        }
    }
    twin
}

/// Every difference between the types of `this` and of `other`.
pub fn diff(this: &[&Type], other: &[&Type]) -> Vec<Change> {
    let mut changes = Vec::new();
    let mut taken = vec![false; other.len()];
    let mut alone: Vec<&Type> = Vec::new();
    for (mine, twin) in this.iter().zip(twins(this, other)) {
        match twin {
            Some(at) => {
                taken[at] = true;
                pair(mine, other[at], &mut changes);
            }
            None => alone.push(mine),
        }
    }
    let whole = |found: &Type, what, in_this: bool| Change {
        name: found.name.clone(),
        kind: found.kind,
        what,
        this: in_this.then(|| heading(found)),
        other: (!in_this).then(|| heading(found)),
    };
    changes.extend(alone.into_iter().map(|found| whole(found, "type_removed", true)));
    changes.extend(
        other.iter().enumerate().filter(|(at, _)| !taken[*at]).map(|(_, found)| whole(found, "type_added", false)),
    );
    changes
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::model::{Field, Payload, Presence, Variant};

    fn field(index: usize, name: &str, in_sequence: Presence) -> Field {
        Field { index, name: Some(name.to_owned()), in_sequence, in_map: in_sequence, skipped_on_serialize: None }
    }

    fn variant(index: usize, name: &str) -> Variant {
        Variant::new(Some(index), Some(name.to_owned()), None, Payload::UnitOrNewtype)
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
            let mut found = Type::new(Kind::Enum, &crate::schema::enums::unnamed(&owned));
            found.variants = names.iter().enumerate().map(|(at, name)| variant(at, name)).collect();
            found
        };
        let (this, other) = (listed(&["open", "close", "halt"]), listed(&["start", "open", "close", "halt"]));
        let changes = diff(&[&this], &[&other]);
        let kinds: Vec<&str> = changes.iter().map(|change| change.what).collect();
        assert_eq!(kinds, ["variant_changed", "variant_changed", "variant_changed", "variant_added"]);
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
}
