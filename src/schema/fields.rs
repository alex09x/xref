/*
 * XRef — serde type shapes: the fields of a struct, a tuple struct or an enum variant
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

use std::collections::{BTreeSet, HashMap};
use std::ops::Range;

use iced_x86::FlowControl;

use super::expect::Expecting;
use super::index::{Index, Shape, Titled};
use super::model::{Confidence, Evidence, Field, Kind, Order, Presence, Type, Unplaced};
use super::serialize::{Emission, emission};
use super::sites::Names;

/// Visitor functions looked at for the names of one type.
const READERS: usize = 8;

/// The names of a type's fields, as far as the binary tells them.
struct Keys {
    /// In declaration order when `order` says so; otherwise in no order.
    names: Vec<String>,
    order: Order,
    /// Names a `missing field` message refuses to default.
    required: BTreeSet<String>,
    /// Every `missing field` message of the visitor was read, so an unnamed field is optional.
    complete: bool,
    /// For each name, its index in declaration order as the field identifier gives it; empty
    /// when `order` is already that order.
    at: Vec<Option<usize>>,
}

/// What a short sequence may leave out.
struct Positions {
    count: usize,
    required: BTreeSet<usize>,
    /// The positions not in `required` are known to default.
    known: bool,
}

/// Positions a short sequence may not leave out, and whether the rest are known to default.
fn sequence(built: &mut Type, shapes: &[Shape], count: usize) -> Positions {
    // A position any copy refuses is required, also a copy that was not read whole. Whether the
    // rest default is known from the copies that were.
    let refused =
        |shape: &Shape| shape.positions.required.iter().copied().filter(|at| *at < count).collect::<Vec<usize>>();
    let required: BTreeSet<usize> = shapes.iter().flat_map(refused).collect();
    let mut whole = shapes.iter().filter(|shape| shape.positions.unresolved == 0).peekable();
    let known = whole.peek().is_some();
    if !known {
        built.doubt(
            Confidence::Inferred,
            "the index passed with the expecting text was not found at every use: a position not shown as required may still be required".to_owned(),
        );
    } else if whole.any(|shape| refused(shape).len() != required.len()) {
        built.doubt(
            Confidence::Inferred,
            "copies of the visitor refuse different positions: a position is shown as required when any copy refuses it".to_owned(),
        );
    }
    Positions { count, required, known }
}

/// `FIELDS` arrays of exactly `count` names taken from `pool` and holding every name of `must`.
fn field_arrays<'a>(index: &Index<'a>, pool: &[&str], must: &[&str], count: usize) -> Vec<(u64, Vec<&'a str>)> {
    let strings = &index.strings;
    let anchors = if must.is_empty() { pool } else { &must[..1] };
    let mut found: Vec<(u64, Vec<&'a str>)> = Vec::new();
    for anchor in anchors.iter().take(64) {
        for slot in strings.slots_named(anchor) {
            for before in 0..count {
                let offset = u64::try_from(before).ok().and_then(|n| n.checked_mul(16));
                let Some(start) = offset.and_then(|offset| slot.place.checked_sub(offset)) else { continue };
                if !strings.is_start(start) || found.iter().any(|(place, _)| *place == start) {
                    continue;
                }
                let texts = strings.array_at(start, count + 1);
                let fits = texts.len() == count
                    && texts.iter().enumerate().all(|(at, text)| pool.contains(text) && !texts[..at].contains(text))
                    && must.iter().all(|name| texts.contains(name));
                if fits {
                    found.push((start, texts));
                }
            }
        }
    }
    found.sort();
    found
}

/// The names of `pool` the reader `function` hands to a `missing field` report kept out of
/// line, and whether every call of such a report was given a name that was found. The message
/// is then not in the reader:
///
/// ```text
/// lea rdi, [name]; mov esi, 4; call missing_field
/// ```
fn handed_to_a_report(index: &Index<'_>, function: &Range<u64>, pool: &[&str]) -> (BTreeSet<String>, bool) {
    let mut known: HashMap<u64, bool> = HashMap::new();
    let mut reports =
        |target: u64| *known.entry(target).or_insert_with(|| target != function.start && index.reports_missing(target));
    let listing = super::strings::listing(index.image, function);
    let calls = listing
        .iter()
        .filter(|instruction| instruction.flow_control() == FlowControl::Call)
        .filter_map(crate::scan::branch_target)
        .filter(|target| reports(*target))
        .count();
    let mut handed = BTreeSet::new();
    let mut loads = 0;
    for name in pool.iter().filter(|_| calls > 0) {
        let own = index.strings.key_loads(name).iter().filter(|load| load.function == function.start);
        let given = own.filter(|load| load.callee.is_some_and(&mut reports)).count();
        if given > 0 {
            handed.insert((*name).to_owned());
            loads += given;
        }
    }
    (handed, loads >= calls)
}

/// The names the functions reading a type mention, attributed to it. Without `count`, the type
/// has as many fields as its reader names.
fn keys(index: &Index<'_>, built: &mut Type, functions: &[Range<u64>], count: Option<usize>) -> Option<Keys> {
    let mut readers: Vec<(usize, Names, &Range<u64>)> = Vec::new();
    let mut seen = BTreeSet::new();
    for function in functions {
        if readers.len() < READERS && seen.insert(function.start) && index.reads_a_map(function) {
            readers.push((index.hosts(function.start), index.names_in(function), function));
        }
    }
    // Built by an older rustc, the visitor formats no message itself: it hands names to serde's
    // error methods. Such a reader only tells the names through a FIELDS array.
    let by_call = readers.is_empty();
    if by_call {
        for function in functions {
            if readers.len() < READERS && index.reports_by_call(function) {
                let names = index.names_in(function);
                if !names.named.is_empty() || !names.loose.is_empty() {
                    readers.push((index.hosts(function.start), names, function));
                }
            }
        }
    }
    readers.sort_by_key(|(hosts, names, _)| (*hosts, usize::MAX - names.named.len()));
    let (hosts, reader, function) = readers.into_iter().next()?;
    let told: Vec<&str> = reader.named.iter().map(|named| named.literal.text.as_str()).collect();
    let loose: Vec<&str> = reader.loose.iter().map(|literal| literal.text.as_str()).collect();
    let pool: Vec<&str> = told.iter().chain(&loose).copied().collect();
    let alone = hosts <= 1;
    let sized = count.is_some();
    let count = count.unwrap_or(told.len());
    let must: &[&str] = if alone && told.len() <= count { &told } else { &[] };
    let arrays = if count == 0 { Vec::new() } else { field_arrays(index, &pool, must, count) };
    let orders: BTreeSet<&Vec<&str>> = arrays.iter().map(|(_, texts)| texts).collect();
    let mut required: BTreeSet<String> =
        reader.named.iter().filter(|named| named.missing).map(|named| named.literal.text.clone()).collect();
    let (handed, every_call_named) = handed_to_a_report(index, function, &pool);
    required.extend(handed);
    // A reader found by its calls may report a missing field through a helper not recognized as
    // a report: a name it does not hand over is not known to take a default.
    let complete = !by_call && !reader.missing_unresolved && every_call_named;
    if let (1, Some((place, texts))) = (orders.len(), arrays.first()) {
        built.evidence.push(Evidence { what: "FIELDS array", address: *place });
        if !alone {
            built.doubt(
                Confidence::Inferred,
                "the visitor is inlined with visitors of other types: the FIELDS array was matched by its length and names".to_owned(),
            );
        }
        let names = texts.iter().map(|text| (*text).to_owned()).collect();
        return Some(Keys { names, order: Order::FieldsArray, required, complete, at: Vec::new() });
    }
    if orders.len() > 1 {
        built.doubt(
            Confidence::Inferred,
            format!("{} FIELDS arrays fit the names: the order is not taken from any", orders.len()),
        );
    }
    if !alone {
        if !by_call {
            built.notes.push(
                "the visitor is inlined with visitors of other types and no FIELDS array tells its names apart"
                    .to_owned(),
            );
        }
        return None;
    }
    let mut names: Vec<String> = told.iter().map(|text| (*text).to_owned()).collect();
    if sized && names.len() < count && names.len() + loose.len() == count {
        built.doubt(
            Confidence::Inferred,
            format!("no message names {}: taken from the names the visitor loads", loose.join(", ")),
        );
        names.extend(loose.iter().map(|text| (*text).to_owned()));
    }
    if names.len() != count || names.is_empty() {
        // A reader found only by its calls may be another type's: it says nothing then.
        if !by_call {
            built.notes.push(format!("the visitor names {} of {count} fields: {}", names.len(), names.join(", ")));
        }
        return None;
    }
    let identified = super::identify::indices(index, functions, &names, count);
    if let Some(address) = identified.function.filter(|_| identified.at.iter().any(Option::is_some)) {
        built.evidence.push(Evidence { what: "field identifier", address });
    }
    if !identified.unclear.is_empty() {
        built.doubt(
            Confidence::Inferred,
            format!(
                "the field identifier gives {} more than one index, or one another name has: not placed by it",
                identified.unclear.join(", ")
            ),
        );
    }
    Some(Keys { names, order: Order::Unknown, required, complete, at: identified.at })
}

/// The names the field identifier places, with those presence pins where it places none.
fn with_pinned(built: &mut Type, mut placed: Vec<Option<String>>, pinned: &[Option<String>]) -> Vec<Option<String>> {
    for (at, name) in pinned.iter().enumerate() {
        let Some(name) = name else { continue };
        match &placed[at] {
            None if !placed.contains(&Some(name.clone())) => placed[at] = Some(name.clone()),
            Some(there) if there == name => {}
            _ => built.doubt(
                Confidence::Inferred,
                format!("presence puts {name} at {at}, which the field identifier does not: left where the identifier puts it"),
            ),
        }
    }
    placed
}

/// The names placed at the index the field identifier gives them.
fn identified(keys: &Keys, count: usize) -> Vec<Option<String>> {
    let mut placed = vec![None; count];
    for (name, at) in keys.names.iter().zip(&keys.at) {
        if let Some(slot) = at.and_then(|at| placed.get_mut(at)) {
            *slot = Some(name.clone());
        }
    }
    placed
}

/// The one way presence pins names to positions: a position that defaults holds a name that
/// defaults, so when the counts leave one choice on either side, it is that one.
fn pinned(keys: &Keys, positions: &Positions) -> Vec<Option<String>> {
    let mut placed = vec![None; positions.count];
    let strict: Vec<&String> = keys.names.iter().filter(|name| keys.required.contains(*name)).collect();
    if !keys.complete || !positions.known || strict.len() != positions.required.len() {
        return placed;
    }
    let lenient: Vec<&String> = keys.names.iter().filter(|name| !keys.required.contains(*name)).collect();
    let defaults: Vec<usize> = (0..positions.count).filter(|at| !positions.required.contains(at)).collect();
    if let ([name], [at]) = (strict.as_slice(), positions.required.iter().collect::<Vec<_>>().as_slice()) {
        placed[**at] = Some((*name).clone());
    }
    if let ([name], [at]) = (lenient.as_slice(), defaults.as_slice()) {
        placed[*at] = Some((*name).clone());
    }
    placed
}

/// The serializer of `names`. `known` is the name at each index as far as it is known before it
/// is looked for (every one when `ordered`): a function that writes a name at another index is
/// not taken for it.
fn serializer(
    index: &Index<'_>,
    built: &mut Type,
    names: &[String],
    ordered: bool,
    known: &[Option<&str>],
) -> Option<Emission> {
    let found = emission(index, names, known)?;
    built.evidence.push(Evidence { what: "serializer", address: found.function });
    // With no order of its own to hold the function to, a writer of a larger type that has
    // these names among its keys looks the same.
    let others = index.strings.names_loaded_in(found.function).saturating_sub(names.len());
    if !ordered && others > 0 {
        built.doubt(
            Confidence::Inferred,
            format!("the function the order is read from writes other keys too ({others}): it may write another type that has these keys"),
        );
    }
    if found.guessed {
        built.doubt(
            Confidence::Inferred,
            "whether the last field is left out by the serializer was read from what its branch tests".to_owned(),
        );
    }
    Some(found)
}

/// Fill in the fields of `built` from its positions and its names.
fn place(index: &Index<'_>, built: &mut Type, keys: Option<&Keys>, positions: &Positions, named: bool) {
    let in_sequence = |at: usize| match (positions.required.contains(&at), positions.known) {
        (true, _) => Presence::Required,
        (false, true) => Presence::Optional,
        (false, false) => Presence::Unknown,
    };
    let mut placed: Vec<Option<String>> = vec![None; positions.count];
    let mut written: Option<Emission> = None;
    if let Some(keys) = keys {
        let fields_array = keys.order == Order::FieldsArray;
        let by_index = identified(keys, positions.count);
        let every = !fields_array && by_index.iter().all(Option::is_some);
        // An order known before the serializer is looked for holds the serializer to it.
        let order: Vec<String> = if every { by_index.iter().flatten().cloned().collect() } else { keys.names.clone() };
        let ordered = fields_array || every;
        let known: Vec<Option<&str>> = if ordered {
            order.iter().map(|name| Some(name.as_str())).collect()
        } else {
            by_index.iter().map(Option::as_deref).collect()
        };
        written = serializer(index, built, &order, ordered, &known);
        let some = by_index.iter().any(Option::is_some);
        let (source, chosen) = match (&written, fields_array, every, some) {
            (_, true, ..) => (Order::FieldsArray, order.into_iter().map(Some).collect()),
            (_, false, true, _) => (Order::Identifier, by_index),
            (Some(found), ..) => (Order::Serializer, found.order.iter().cloned().map(Some).collect()),
            (None, false, false, true) => (Order::Identifier, with_pinned(built, by_index, &pinned(keys, positions))),
            (None, false, false, false) => {
                let pinned = pinned(keys, positions);
                (if pinned.iter().any(Option::is_some) { Order::Presence } else { Order::Unknown }, pinned)
            }
        };
        placed = chosen;
        built.order = Some(source);
    } else if named {
        built.order = Some(Order::Positional);
    }
    let in_map = |name: &str| match keys {
        Some(keys) if keys.required.contains(name) => Presence::Required,
        Some(keys) if keys.complete => Presence::Optional,
        _ => Presence::Unknown,
    };
    let skipped = |name: &str| {
        let found = written.as_ref()?;
        found.skipped[found.order.iter().position(|written| written == name)?]
    };
    for (at, name) in placed.iter().enumerate() {
        built.fields.push(Field {
            index: at,
            name: name.clone(),
            in_sequence: in_sequence(at),
            in_map: name.as_deref().map_or(Presence::Unknown, &in_map),
            skipped_on_serialize: name.as_deref().and_then(&skipped),
        });
    }
    for name in keys.into_iter().flat_map(|keys| &keys.names).filter(|name| !placed.contains(&Some((*name).clone()))) {
        built.unplaced.push(Unplaced { name: name.clone(), in_map: in_map(name), skipped_on_serialize: skipped(name) });
    }
    let conflict =
        built.fields.iter().any(|field| field.in_sequence == Presence::Optional && field.in_map == Presence::Required);
    if conflict {
        built.doubt(
            Confidence::Inferred,
            "a field defaults in a sequence but is required in a map: the names may belong to another type".to_owned(),
        );
    }
}

/// The shape of the struct, tuple struct or variant named by `expecting`.
pub fn build(index: &Index<'_>, expecting: &Expecting) -> Type {
    let mut built = Type::new(expecting.kind, &expecting.name);
    let shapes = index.shapes_of(expecting);
    if let Some(shape) = shapes.first() {
        built.evidence.push(Evidence { what: "expecting text", address: shape.slot });
    }
    built
        .evidence
        .extend(shapes.iter().take(4).map(|shape| Evidence { what: "visitor", address: shape.function.start }));
    let positions = sequence(&mut built, shapes, expecting.elements);
    let named = matches!(expecting.kind, Kind::Struct | Kind::StructVariant);
    let mut functions: Vec<Range<u64>> = shapes.iter().map(|shape| shape.function.clone()).collect();
    functions.extend(index.readers_of(expecting.kind, &expecting.name).cloned());
    let keys = if named { keys(index, &mut built, &functions, Some(expecting.elements)) } else { None };
    place(index, &mut built, keys.as_ref(), &positions, named);
    built
}

/// The shape of a struct or a struct variant the binary reads by key only: no positional
/// visitor of it was found, so the number of fields is the number of names its reader mentions.
pub fn build_keyed(index: &Index<'_>, titled: &Titled) -> Option<Type> {
    let mut built = Type::new(titled.kind, &titled.name);
    built.evidence.push(Evidence { what: "expecting text", address: titled.address });
    built
        .evidence
        .extend(titled.readers.iter().take(4).map(|reader| Evidence { what: "visitor", address: reader.start }));
    let keys = keys(index, &mut built, &titled.readers, None)?;
    let positions = Positions { count: keys.names.len(), required: BTreeSet::new(), known: false };
    place(index, &mut built, Some(&keys), &positions, true);
    built
        .notes
        .push("no positional reader of it was found: what a short sequence may leave out is not known".to_owned());
    Some(built)
}
