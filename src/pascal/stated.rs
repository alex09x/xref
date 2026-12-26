/*
 * XRef — classes of variables the reader states (`c --type arg_1=TClass`) and the class a parameter fits (#431)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A parameter that holds an object is often untyped: the debug information has no parameter
//! types, and the function is no method of that class. The reader may state the class, and the
//! fields then read by name as those of `self` do. When every offset read through a parameter
//! starts a field of one class, the header says so and leaves the decision to the reader.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use super::Classes;
use super::access::{deref, is_word};
use super::typed::Value;
use crate::image::Image;

/// Fewer distinct offsets than this fit too many classes to say anything.
const MIN_OFFSETS: usize = 3;
/// The most records held in one another that are looked into.
const MAX_NESTING: usize = 8;

/// `VAR=CLASS`: `arg_1=TSettings`, `slot_80=TRequest`, `arg_0->Owner=TForm`, or `0x202530=TConfig`
/// for the record at an address.
pub fn parse(text: &str) -> Result<(String, String), String> {
    let (var, class) = text.split_once('=').ok_or("expected VAR=CLASS, as in arg_1=TSettings")?;
    let (var, class) = (var.trim(), class.trim());
    let place = crate::cli::hex_address(var).is_some();
    if var.is_empty() || (!place && super::access::chain_len(var) != var.len()) {
        return Err(format!(
            "{var:?} is no variable or member of the listing, as in arg_1, slot_80 or arg_0->Owner, and no address"
        ));
    }
    if class.is_empty() {
        return Err(format!("no class is given for {var}"));
    }
    Ok((var.to_owned(), class.to_owned()))
}

/// The stated classes by variable. A class `xref classes` does not list is an error.
pub fn resolve(image: &Image, stated: &[(String, String)]) -> Result<HashMap<String, Value>, String> {
    if stated.is_empty() {
        return Ok(HashMap::new());
    }
    let classes = super::classes(image).ok_or(
        "--type needs the classes `xref classes` lists, and this binary has none (Free Pascal, Delphi, IL2CPP)",
    )?;
    let mut values = HashMap::new();
    for (var, name) in stated {
        let unknown = |kind| format!("no {kind} is named {name:?}; see `xref classes`");
        // At an address stands the record itself (`record_globals` names it), and a variable holds
        // the address of one.
        if crate::cli::hex_address(var).is_some() {
            classes.record_named(name).ok_or_else(|| unknown("record"))?;
            continue;
        }
        let object = classes.named(name).map(|class| Value::Object(class.vmt));
        let value = object.or_else(|| classes.record_named(name).map(|(type_info, _)| Value::Record(type_info)));
        values.insert(var.clone(), value.ok_or_else(|| unknown("class"))?);
    }
    Ok(values)
}

/// The header lines about the stated variables of `text`, the listing before any naming.
pub fn notes(text: &str, stated: &[(String, String)]) -> Vec<String> {
    let used: BTreeSet<&str> = text.split(|c: char| !c.is_ascii() || !is_word(c as u8)).collect();
    let line = |(var, class): &(String, String)| {
        let root = var.split(['-', '.', '[']).next().unwrap_or(var);
        if used.contains(root) || crate::cli::hex_address(var).is_some() {
            format!("{var}: a {class}, stated with --type")
        } else {
            format!("{var}: stated with --type, but this function has no {root}")
        }
    };
    stated.iter().map(line).collect()
}

/// The parameters of `text` every offset of which starts a field of one class: `arg_1: fits TFoo
/// (14 of 14 offsets named)`. The classes that inherit those fields fit as well, so the ancestor
/// all of them share is the one named; two unrelated classes that fit name none.
pub fn hints(text: &str, classes: &Classes) -> Vec<String> {
    let mut read: BTreeMap<&str, BTreeSet<u64>> = BTreeMap::new();
    for (at, _) in text.match_indices("*(") {
        if let Some((base, offset, _)) = deref(&text[at..]).filter(|(base, ..)| parameter(base).is_some()) {
            read.entry(base).or_default().insert(offset);
        }
    }
    let mut found: Vec<(&str, &BTreeSet<u64>, u64)> = Vec::new();
    for (&base, offsets) in read.iter().filter(|(_, offsets)| offsets.len() >= MIN_OFFSETS) {
        if let Some(class) = fitting(classes, offsets) {
            found.push((base, offsets, class));
        }
    }
    found.sort_by_key(|(base, ..)| parameter(base));
    let line = |(base, offsets, class): (&str, &BTreeSet<u64>, u64)| {
        let count = offsets.len();
        let name = classes.at(class).map_or("?", |class| class.name.as_str());
        format!("{base}: fits {name} ({count} of {count} offsets named); --type {base}={name} names them")
    };
    found.into_iter().map(line).collect()
}

impl Classes {
    /// The offsets each class has a field at, its ancestors' and those of the records it holds in
    /// place included.
    fn field_starts(&self) -> &[(u64, BTreeSet<u64>)] {
        self.starts.get_or_init(|| self.iter().map(|class| (class.vmt, self.starts_of(class.vmt))).collect())
    }

    fn starts_of(&self, vmt: u64) -> BTreeSet<u64> {
        let mut starts = BTreeSet::new();
        for (offset, member) in self.fields(vmt) {
            starts.insert(offset);
            if let Some(record) = member.record {
                self.record_starts(record, offset, 0, &mut starts);
            }
        }
        starts
    }

    fn record_starts(&self, record: u64, base: u64, depth: usize, into: &mut BTreeSet<u64>) {
        for field in self.record(record).filter(|_| depth < MAX_NESTING).into_iter().flat_map(|record| &record.fields) {
            into.insert(base + field.offset);
            if let Some(inner) = field.type_info {
                self.record_starts(inner, base + field.offset, depth + 1, into);
            }
        }
    }
}

/// The number of a parameter's name, `arg_1`.
fn parameter(name: &str) -> Option<u32> {
    name.strip_prefix("arg_")?.parse().ok()
}

/// The only class, but for its descendants, with a field at each of `offsets`.
fn fitting(classes: &Classes, offsets: &BTreeSet<u64>) -> Option<u64> {
    let fits: BTreeSet<u64> = classes
        .field_starts()
        .iter()
        .filter(|(_, starts)| offsets.iter().all(|offset| starts.contains(offset)))
        .map(|(vmt, _)| *vmt)
        .collect();
    // The top of the lineage of any one of them, among those that fit.
    let first = *fits.first()?;
    let top = classes.lineage(first).map(|class| class.vmt).filter(|vmt| fits.contains(vmt)).last()?;
    fits.iter().all(|&vmt| classes.lineage(vmt).any(|class| class.vmt == top)).then_some(top)
}

#[cfg(test)]
#[path = "stated_tests.rs"]
mod tests;
