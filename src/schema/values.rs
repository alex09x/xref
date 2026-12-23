/*
 * XRef — serde type shapes: the value each field holds, from the code that reads it
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

mod joined;
mod null;
mod places;
mod reader;
mod regions;
mod signs;

use std::collections::{BTreeMap, BTreeSet};

use rayon::prelude::*;

use super::enums::VariantArray;
use super::expect::Expecting;
use super::index::Index;
use super::model::{Kind, Presence, Type};
use super::sites::{Named, names};
use super::value::Value;
use joined::agreed;
pub use joined::together;
use places::{Stretch, placed};
use reader::{Reader, body_of};
use regions::{Reads, Region};

/// Visitor functions of one type looked at.
const READERS: usize = 8;

/// A value one copy of a visitor reads, and the function that reads it when it has one of its own.
#[derive(Clone)]
struct Seen {
    value: Value,
    by: Option<u64>,
    /// The code it was read from is that of the field alone.
    clean: bool,
}

/// Values by the place of the field, and by its name.
#[derive(Default)]
struct Found {
    by_place: BTreeMap<usize, Vec<Seen>>,
    by_name: BTreeMap<String, Vec<Seen>>,
}

/// What the visitor of `found` at `start` reads for each field.
fn read_by(index: &Index<'_>, reader: &Reader<'_>, found: &Type, start: u64) -> Found {
    let mut values = Found::default();
    let Some(function) = index.image.function_at(start) else { return values };
    let owner = found.name.split_once("::").map_or(found.name.as_str(), |(owner, _)| owner);
    let count = found.fields.len();
    let expecting = Expecting { kind: found.kind, name: found.name.clone(), elements: count };
    let slots: Vec<u64> = index.shapes_of(&expecting).iter().map(|shape| shape.slot).collect();
    let body = body_of(index.image, &function);
    let reads = Reads::new(&body);
    let read = |region: &Region, most: usize| -> Vec<Seen> {
        reader
            .feed(&body, region, Some(owner))
            .take(most)
            .map(|(value, by)| Seen { value, by, clean: !region.spills })
            .collect()
    };
    let uses = body
        .listing
        .iter()
        .enumerate()
        .filter(|(_, ins)| ins.is_ip_rel_memory_operand() && slots.contains(&ins.ip_rel_memory_address()));
    let sites: Vec<usize> = uses.map(|(at, _)| at).collect();
    // Past the last element the code goes on to what comes after the type.
    let alone = index.hosts(start) <= 1;
    let (ahead, stretches) = reads.by_position(&sites, count);
    let stretches: Vec<Stretch<Seen>> = stretches
        .into_iter()
        .filter(|(places, _)| alone || places.end < count)
        .map(|(places, region)| {
            let spare = usize::from(places.end < count);
            Stretch { values: read(&region, places.len() + spare), places }
        })
        .collect();
    let ahead = ahead.map_or_else(Vec::new, |region| read(&region, usize::MAX));
    for (place, value) in placed(&ahead, &stretches, count, alone) {
        values.by_place.entry(place).or_default().push(value);
    }
    let keys = names(&body, &index.strings, &index.sites_in(&body), &index.messages);
    let checked: Vec<&Named> = keys.named.iter().filter(|named| !named.duplicates.is_empty()).collect();
    let at = |named: &&Named| named.duplicates.iter().filter_map(|ip| body.at(*ip)).collect();
    let loads: Vec<Vec<usize>> = checked.iter().map(at).collect();
    for (named, regions) in checked.iter().zip(reads.by_key(&loads)) {
        for region in regions {
            if let Some(value) = read(&region, 1).pop() {
                values.by_name.entry(named.literal.text.clone()).or_default().push(value);
            }
        }
    }
    // A key names its field; the order of the elements is worked out. Where the two disagree for
    // one field, the order was worked out wrong.
    let agrees = found.fields.iter().all(|field| {
        let named = field.name.as_ref().and_then(|name| values.by_name.get(name));
        let (Some(named), Some(placed)) = (named, values.by_place.get(&field.index)) else { return true };
        placed.iter().all(|one| named.iter().any(|other| together(&one.value, &other.value).is_some()))
    });
    if !agrees {
        values.by_place.clear();
    }
    values
}

/// What the visitors of `found` at `functions` read for each field.
fn read_fields(index: &Index<'_>, reader: &Reader<'_>, found: &Type, functions: &[u64]) -> Found {
    let mut values = Found::default();
    for start in functions.iter().take(READERS) {
        let read = read_by(index, reader, found, *start);
        for (place, seen) in read.by_place {
            values.by_place.entry(place).or_default().extend(seen);
        }
        for (name, seen) in read.by_name {
            values.by_name.entry(name).or_default().extend(seen);
        }
    }
    values
}

/// A field a sequence must hold and a map may leave out is an `Option`: only the read of one
/// takes a missing key for a null, and a default would do for both.
fn with_option(value: Option<Value>, in_sequence: Presence, in_map: Presence) -> Option<Value> {
    let optional = in_sequence == Presence::Required && in_map == Presence::Optional;
    if optional && value.as_ref().is_none_or(|value| value.kind != "option") {
        return Some(Value::option_of(value));
    }
    value
}

/// The value the copies in `seen` read together, and the functions that read it.
fn settled(seen: &[&Seen]) -> (Option<Value>, Vec<u64>) {
    let clean: Vec<&Seen> = seen.iter().copied().filter(|seen| seen.clean).collect();
    let seen = if clean.is_empty() { seen } else { clean.as_slice() };
    let values: Vec<Value> = seen.iter().map(|seen| seen.value.clone()).collect();
    let functions: BTreeSet<u64> = seen.iter().filter_map(|seen| seen.by).collect();
    let value = agreed(&values);
    let functions = if value.is_some() { functions.into_iter().collect() } else { Vec::new() };
    (value, functions)
}

/// Give every field of `types` the value its visitors read. `functions` are the functions that
/// read each type, and `lists` the lists of variant names.
pub fn fill(index: &Index<'_>, types: &mut [Type], functions: &[Vec<u64>], lists: &[VariantArray]) {
    let reader = Reader::new(index, types, lists.iter().map(|list| (list.place, list.names.as_slice())));
    types.par_iter_mut().zip(functions).for_each(|(found, functions)| {
        if found.kind == Kind::Enum || (found.fields.is_empty() && found.unplaced.is_empty()) {
            return;
        }
        let values = read_fields(index, &reader, found, functions);
        for field in &mut found.fields {
            let named = field.name.as_ref().and_then(|name| values.by_name.get(name));
            let seen: Vec<&Seen> = values.by_place.get(&field.index).into_iter().chain(named).flatten().collect();
            let (value, read_by) = settled(&seen);
            field.value = with_option(value, field.in_sequence, field.in_map);
            field.read_by = read_by;
        }
        for field in &mut found.unplaced {
            let seen: Vec<&Seen> = values.by_name.get(&field.name).into_iter().flatten().collect();
            (field.value, field.read_by) = settled(&seen);
        }
    });
}

#[cfg(test)]
mod tests;
