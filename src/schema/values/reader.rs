/*
 * XRef — serde type shapes: the value a region of code or a whole function reads
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::sync::{PoisonError, RwLock};

use iced_x86::FlowControl;

use super::joined::{LIST, NEWTYPE};
use super::regions::Region;
use super::signs::{Event, Sign, events};
use crate::image::Image;
use crate::schema::catalog::expects::visitor_text;
use crate::schema::code::Body;
use crate::schema::index::Index;
use crate::schema::model::{Kind, Type};
use crate::schema::sites::Message;
use crate::schema::value::Value;
use crate::tables::tables;

/// Functions that show nothing themselves and are followed one into the next.
const SILENT: usize = 5;
/// Values read inside one value.
const INNER: usize = 16;
/// Functions read one inside another.
const DEEPEST: usize = 24;
/// The longest function looked into, in bytes.
const LONGEST: u64 = 1 << 18;

/// Answers kept across the types of a binary.
type Kept<K, V> = RwLock<HashMap<K, V>>;

pub struct Reader<'a> {
    index: &'a Index<'a>,
    image: &'a Image,
    /// The keys of each named struct.
    keys: HashMap<String, HashSet<String>>,
    /// What the names of the binary's own types stand for, by the address code loads.
    titles: HashMap<u64, Value>,
    /// Tuple structs of more than one field: a tuple struct that is none of them is a newtype.
    tuples: HashSet<String>,
    /// Functions that read a struct by its keys, by the message for a key that comes twice.
    structs: HashSet<u64>,
    texts: Kept<u64, Option<Value>>,
    values: Kept<(u64, usize), Option<Value>>,
}

/// A value read, and whether what comes after it in the same code is still its own: the fields
/// of a type whose visitor is inlined follow the type's name.
struct Read {
    value: Value,
    sealed: bool,
    /// The function that read it, when one called once did.
    by: Option<u64>,
    /// The instruction that shows it.
    at: usize,
}

/// The signs of one region, read one after another.
pub struct Feed<'r, 'a> {
    reader: &'r Reader<'a>,
    signs: std::vec::IntoIter<Event>,
    /// Silent functions that may still be followed.
    silent: usize,
    /// The function the signs are of, when they are of a whole one.
    own: Option<u64>,
    /// The functions above whose visitors opened a list or the like before they called on.
    path: Vec<u64>,
    /// The place in `path` of the first function called again below: no answer was known there.
    cut: usize,
}

impl Iterator for Feed<'_, '_> {
    type Item = (Value, Option<u64>);

    /// The next value of the region, and the function that reads it when it has one of its own.
    fn next(&mut self) -> Option<Self::Item> {
        self.value(false).map(|read| (read.value, read.by))
    }
}

impl Feed<'_, '_> {
    /// The next value; `listed` when it is an element of a list that is known.
    fn value(&mut self, listed: bool) -> Option<Read> {
        while let Some(Event { at, looped, sign, .. }) = self.signs.next() {
            // Read again and again, and no list was opened: its visitor is not named.
            let wrapped = looped && !listed;
            let read = match sign {
                Sign::Calls(target) if Some(target) == self.own => None,
                Sign::Calls(target) => {
                    let (value, cut) = self.reader.value_of(target, self.silent, &self.path);
                    self.cut = self.cut.min(cut);
                    value.map(|value| Read { value, sealed: false, by: (!looped).then_some(target), at })
                }
                Sign::Null(after) => return self.value(listed).map(|read| optional(read, looped, &after)),
                Sign::Opens(value) | Sign::Within(value) => Some(self.opened(at, value, listed || wrapped)),
            };
            let Some(read) = read else { continue };
            if !wrapped {
                return Some(read);
            }
            self.silent = SILENT;
            let value = Value { of: vec![read.value], ..Value::new(LIST) };
            return Some(Read { value, by: None, ..read });
        }
        None
    }

    /// `value` with what is read inside it.
    fn opened(&mut self, at: usize, mut value: Value, listed: bool) -> Read {
        self.silent = SILENT;
        if let Some(own) = self.own.filter(|own| self.path.last() != Some(own)) {
            self.path.push(own);
        }
        let mut sealed = value.kind == "type";
        let list = matches!(value.kind, "seq" | "map" | "array" | "other");
        for _ in 0..value.arity().min(INNER) {
            let Some(inner) = self.value(listed || list) else { break };
            // The loop over the elements is in a function of its own.
            if list && inner.by.is_some() && (inner.value.kind == LIST || inner.value.is_like(&value)) {
                value.of.extend(inner.value.of);
                break;
            }
            value.of.push(inner.value);
            sealed = inner.sealed;
            if sealed {
                break;
            }
        }
        Read { value, sealed, by: None, at }
    }
}

/// What a check for a null makes of the value read after it. `after` are the instructions that run
/// when there is one, and `looped` tells that every element of a list is checked.
fn optional(read: Read, looped: bool, after: &[bool]) -> Read {
    // Read with a null too, the value takes one or refuses it itself; a unit is one.
    if after[read.at] || matches!(read.value.kind, "option" | "unit") {
        return read;
    }
    if looped && read.by.is_none() && read.value.kind == LIST {
        let element = Value::option_of(read.value.of.first().cloned());
        return Read { value: Value { of: vec![element], ..read.value }, ..read };
    }
    Read { value: Value::option_of(Some(read.value)), ..read }
}

/// `function` with its jump tables and the calls that do not come back.
pub fn body_of(image: &Image, function: &Range<u64>) -> Body {
    let body = Body::new(image, function);
    let indirect = body.listing.iter().any(|ins| ins.flow_control() == FlowControl::IndirectBranch);
    let body = if indirect { body.with_tables(&tables(image, function)) } else { body };
    body.with_dead_ends(image)
}

fn newtype(name: &str) -> Value {
    Value { name: Some(name.to_owned()), ..Value::new(NEWTYPE) }
}

impl<'a> Reader<'a> {
    pub fn new<'l>(index: &'a Index<'a>, types: &[Type], lists: impl Iterator<Item = (u64, &'l [String])>) -> Self {
        let mut titles: HashMap<u64, Value> =
            index.taggings.iter().map(|text| (text.address, Value::named(&text.name))).collect();
        for shape in &index.shapes {
            let name = &shape.expecting.name;
            let own = if shape.expecting.kind == Kind::NewtypeStruct { newtype(name) } else { Value::named(name) };
            titles.insert(shape.slot, own);
        }
        // Each copy of a visitor may have its own copy of the list of names.
        for (place, names) in lists {
            let listed = |found: &&Type| {
                let own = found.variants.iter().map(|variant| variant.name.as_deref());
                found.kind == Kind::Enum && own.eq(names.iter().map(|name| Some(name.as_str())))
            };
            if let Some(found) = types.iter().find(listed) {
                titles.insert(place, Value::named(&found.name));
            }
        }
        let tuples = types.iter().filter(|found| found.kind == Kind::TupleStruct).map(|found| found.name.clone());
        let mut keys: HashMap<String, HashSet<String>> = HashMap::new();
        for found in types {
            let placed = found.fields.iter().filter_map(|field| field.name.clone());
            let names = placed.chain(found.unplaced.iter().map(|field| field.name.clone()));
            keys.entry(found.name.clone()).or_default().extend(names);
        }
        Self {
            index,
            image: index.image,
            keys,
            titles,
            tuples: tuples.collect(),
            structs: index.functions_with(Message::DuplicateField).iter().map(|function| function.start).collect(),
            texts: RwLock::default(),
            values: RwLock::default(),
        }
    }

    /// What the visitor or the name loaded from `at` stands for.
    fn title(&self, at: u64) -> Option<Value> {
        if let Some(own) = self.titles.get(&at) {
            return Some(own.clone());
        }
        if let Some(known) = self.texts.read().unwrap_or_else(PoisonError::into_inner).get(&at) {
            return known.clone();
        }
        let shown = visitor_text(self.image, at).map(|text| match text.strip_prefix("tuple struct ") {
            Some(name) if !self.tuples.contains(name) => newtype(name),
            _ => Value::from_text(&text),
        });
        self.texts.write().unwrap_or_else(PoisonError::into_inner).insert(at, shown.clone());
        shown
    }

    /// The values `region` reads. Inside the visitor of the type `within` that type is named by
    /// the errors of the visitor itself: a field that holds one is read by a call.
    pub fn feed(&self, body: &Body, region: &Region, within: Option<&str>) -> Feed<'_, 'a> {
        let own = |sign: &Sign| match sign {
            Sign::Opens(value) | Sign::Within(value) => within.is_some() && value.name.as_deref() == within,
            Sign::Null(_) | Sign::Calls(_) => false,
        };
        let mut signs = events(self.image, body, region, |at| self.title(at));
        signs.retain(|event| !own(&event.sign));
        let signs = signs.into_iter();
        Feed { reader: self, signs, silent: SILENT, own: None, path: Vec::new(), cut: usize::MAX }
    }

    /// Whether `value`, a list no visitor names, is what a field of a struct holds and not what
    /// `function` reads. The loop is then the one over the keys of that struct, whose name is not in
    /// its reader: it refuses second copies of keys the struct in the list does not have.
    fn is_of_a_field(&self, function: &Range<u64>, value: &Value) -> bool {
        let inner = value.of.first().and_then(|inner| self.keys.get(inner.name.as_ref()?));
        let Some(own) = inner.filter(|own| value.kind == LIST && !own.is_empty()) else { return false };
        self.structs.contains(&function.start)
            && self.index.names_in(function).named.iter().any(|key| key.duplicate && !own.contains(&key.literal.text))
    }

    /// What the function at `start` reads, called below the functions of `path`. With it, the
    /// place in `path` of the first one called again: the answer was then worked out without that
    /// call, holds for this path only, and is not kept, or it would depend on which type was read
    /// first.
    fn value_of(&self, start: u64, silent: usize, path: &[u64]) -> (Option<Value>, usize) {
        let Some(below) = silent.checked_sub(1) else { return (None, usize::MAX) };
        let key = (start, silent);
        if let Some(at) = path.iter().position(|above| *above == start) {
            return (None, at);
        }
        if let Some(known) = self.values.read().unwrap_or_else(PoisonError::into_inner).get(&key) {
            return (known.clone(), usize::MAX);
        }
        if path.len() >= DEEPEST {
            return (None, 0);
        }
        let short = |function: &Range<u64>| function.start == start && function.end - function.start <= LONGEST;
        let mut cut = usize::MAX;
        let value = self.image.function_at(start).filter(short).and_then(|function| {
            let body = body_of(self.image, &function);
            let feed = self.feed(&body, &Region::whole(&body), None);
            // A struct whose name is not in its reader: what comes first is the value of a field.
            let titled = feed.signs.as_slice().iter().any(|event| matches!(event.sign, Sign::Within(_)));
            if self.structs.contains(&start) && !titled {
                return None;
            }
            let mut feed = Feed { silent: below, own: Some(start), path: path.to_vec(), ..feed };
            let read = feed.next();
            cut = feed.cut;
            read.map(|(value, _)| value).filter(|value| !self.is_of_a_field(&function, value))
        });
        if cut > path.len() {
            self.values.write().unwrap_or_else(PoisonError::into_inner).insert(key, value.clone());
        }
        (value, cut)
    }
}
