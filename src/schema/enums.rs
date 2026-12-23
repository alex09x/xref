/*
 * XRef — serde type shapes: enums (variant names, indices, payloads and tagging)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A derived enum visitor refuses an unknown name with `unknown_variant(name, VARIANTS)`, so the
//! array of variant names, in declaration order, is the argument of that call. A variant with a
//! struct or tuple payload also has its own visitor, whose text gives the enum's Rust name
//! (`struct variant Action::Move with 2 elements`). The tagging shows in a text of the enum's
//! deserializer (`internally tagged enum Action`).

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use iced_x86::Code;

use super::code::{Body, calls};
use super::expect::normalized;
use super::index::{Index, TagKind, TagText};
use super::model::{Confidence, Evidence, Kind, Payload, Tagging, Type, Variant};
use super::serialize::first_written;
use super::sites::Message;
use super::strings::is_wire_name;
use crate::scan::{Query, search};

/// Instructions before a call looked at for the array it is given.
const BEFORE_CALL: usize = 40;
/// The note of a named enum whose list of variant names was not found.
pub const NO_LIST: &str =
    "no list of its variant names was found: only variants with a struct or tuple payload are shown";

/// A `VARIANTS` array and the functions that pass it to `unknown_variant`.
#[derive(Clone, Debug)]
pub struct VariantArray {
    pub place: u64,
    pub names: Vec<String>,
    pub functions: Vec<u64>,
}

/// A variant with a struct or tuple payload: it has a visitor of its own.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Carried {
    ident: String,
    payload: Payload,
}

pub struct Enums<'a> {
    index: &'a Index<'a>,
    pub arrays: Vec<VariantArray>,
    /// Variants with a struct or tuple payload, by the enum's Rust name.
    carried: BTreeMap<String, Vec<Carried>>,
}

/// The array of names starting at `place`, when every element is a name.
fn names_at(index: &Index<'_>, place: u64) -> Option<Vec<String>> {
    index.strings.slot_at(place)?;
    let texts = index.strings.array_at(place, 4096);
    // The place of a panic begins with a `&str` too: the path of a source file.
    let source = |text: &str| Path::new(text).extension().is_some_and(|extension| extension == "rs");
    let named = |text: &&str| is_wire_name(text) && !source(text);
    texts.iter().all(named).then(|| texts.iter().map(|text| (*text).to_owned()).collect())
}

/// The address a `lea` at `listing[at]` loads.
fn loaded(body: &Body, at: usize) -> Option<u64> {
    let instruction = body.listing.get(at)?;
    (instruction.code() == Code::Lea_r64_m && instruction.is_ip_rel_memory_operand())
        .then(|| instruction.ip_rel_memory_address())
}

fn arrays(index: &Index<'_>) -> Vec<VariantArray> {
    let mut found: BTreeMap<u64, (Vec<String>, BTreeSet<u64>)> = BTreeMap::new();
    let mut record = |place: u64, names: Vec<String>, function: u64| {
        found.entry(place).or_insert_with(|| (names, BTreeSet::new())).1.insert(function);
    };
    for refuser in index.functions_with(Message::UnknownVariant) {
        // The refusal is inlined: the visitor loads the array itself.
        let body = Body::new(index.image, &refuser);
        for at in 0..body.listing.len() {
            if let Some((place, names)) = loaded(&body, at).and_then(|place| Some((place, names_at(index, place)?))) {
                record(place, names, refuser.start);
            }
        }
        for call in search(index.image, &Query::Branch(refuser.start)) {
            let body = Body::new(index.image, &call.function);
            let Some(at) = body.at(call.ip) else { continue };
            let given = (at.saturating_sub(BEFORE_CALL)..at)
                .rev()
                .find_map(|before| loaded(&body, before).and_then(|place| Some((place, names_at(index, place)?))));
            if let Some((place, names)) = given {
                record(place, names, call.function.start);
            }
        }
    }
    found
        .into_iter()
        .map(|(place, (names, functions))| VariantArray { place, names, functions: functions.into_iter().collect() })
        .collect()
}

/// A name for an enum whose Rust name the binary does not hold: its first variants.
pub fn unnamed(names: &[String]) -> String {
    let shown: Vec<&str> = names.iter().take(3).map(String::as_str).collect();
    format!("{{{}{}}}", shown.join("|"), if names.len() > shown.len() { "|…" } else { "" })
}

impl<'a> Enums<'a> {
    pub fn new(index: &'a Index<'a>) -> Self {
        let mut carried: BTreeMap<String, Vec<Carried>> = BTreeMap::new();
        let mut add = |name: &str, payload: Payload| {
            let Some((owner, ident)) = name.split_once("::") else { return };
            let of = carried.entry(owner.to_owned()).or_default();
            if !of.iter().any(|known| known.ident == ident) {
                of.push(Carried { ident: ident.to_owned(), payload });
            }
        };
        for expecting in index.types() {
            match expecting.kind {
                Kind::StructVariant => add(&expecting.name, Payload::Struct { fields: Some(expecting.elements) }),
                Kind::TupleVariant => add(&expecting.name, Payload::Tuple { elements: Some(expecting.elements) }),
                _ => {}
            }
        }
        // A variant read by key only has no count in its text.
        for titled in &index.titles {
            match titled.kind {
                Kind::StructVariant => add(&titled.name, Payload::Struct { fields: None }),
                Kind::TupleVariant => add(&titled.name, Payload::Tuple { elements: None }),
                _ => {}
            }
        }
        Self { index, arrays: arrays(index), carried }
    }

    fn tag_text(&self, name: &str) -> Option<&'a TagText> {
        self.index.taggings.iter().find(|tagging| tagging.name == name)
    }

    /// The Rust names of every enum the binary names.
    pub fn names(&self) -> BTreeSet<String> {
        let tagged = self.index.taggings.iter().map(|tagging| tagging.name.clone());
        let titled =
            self.index.titles.iter().filter(|titled| titled.kind == Kind::Enum).map(|titled| titled.name.clone());
        self.carried.keys().cloned().chain(tagged).chain(titled).collect()
    }

    /// Starts of the functions that load the enum's tagging text or use its visitor.
    fn readers(&self, name: &str) -> BTreeSet<u64> {
        let tagged =
            self.tag_text(name).into_iter().flat_map(|text| text.loads.iter().map(|(function, _)| function.start));
        tagged.chain(self.index.readers_of(Kind::Enum, name).map(|function| function.start)).collect()
    }

    /// The list of variant names of the enum: the one its own reader is given, or the one
    /// holding the wire name of every variant that has a visitor.
    fn array_of(&self, name: &str, built: &mut Type) -> Option<&VariantArray> {
        let readers = self.readers(name);
        let given: Vec<&VariantArray> = self
            .arrays
            .iter()
            .filter(|array| array.functions.iter().any(|function| readers.contains(function)))
            .collect();
        let idents: Vec<String> =
            self.carried.get(name).into_iter().flatten().map(|carried| normalized(&carried.ident)).collect();
        let holds = |array: &&VariantArray| {
            let wire: Vec<String> = array.names.iter().map(|name| normalized(name)).collect();
            !idents.is_empty() && idents.iter().all(|ident| wire.contains(ident))
        };
        let fitting: Vec<&VariantArray> = match given.iter().copied().filter(holds).collect::<Vec<_>>() {
            both if !both.is_empty() => both,
            _ if !given.is_empty() && idents.is_empty() => given,
            _ => self.arrays.iter().filter(holds).collect(),
        };
        let lists: BTreeSet<&Vec<String>> = fitting.iter().map(|array| &array.names).collect();
        if lists.len() > 1 {
            built.doubt(
                Confidence::Inferred,
                format!("{} lists of variant names fit its variants: the shortest is shown", lists.len()),
            );
        }
        fitting.into_iter().min_by_key(|array| (array.names.len(), array.place))
    }

    /// The tag name loaded next to the tagging text.
    fn tag_name(&self, text: &TagText) -> Option<String> {
        text.loads.iter().find_map(|(function, ip)| {
            let body = Body::new(self.index.image, function);
            let at = body.at(*ip)?;
            let near = (at.saturating_sub(8)..(at + 9).min(body.listing.len())).filter(|other| *other != at);
            let mut names: Vec<(usize, String)> = near
                .filter_map(|other| Some((other.abs_diff(at), body.literal(&self.index.strings, other)?)))
                .filter(|(_, literal)| literal.exact && is_wire_name(&literal.text))
                .map(|(distance, literal)| (distance, literal.text))
                .collect();
            names.sort();
            names.into_iter().next().map(|(_, name)| name)
        })
    }

    /// The tag and content keys of an adjacently tagged enum: the two names its visitor's
    /// messages mention. The tag is the first of them in the `FIELDS` array when the binary
    /// keeps it, otherwise the one a serializer writes first.
    fn tag_and_content(&self, name: &str, built: &mut Type) -> (Option<String>, Option<String>) {
        // The visitor reads its map itself or in a function it calls.
        let mut maps: BTreeSet<u64> = BTreeSet::new();
        for reader in self.index.readers_of(Kind::Enum, name) {
            maps.insert(reader.start);
            maps.extend(calls(self.index.image, reader.start));
        }
        let mut pairs: BTreeSet<Vec<String>> = BTreeSet::new();
        for reader in maps.into_iter().filter_map(|start| self.index.image.function_at(start)) {
            if !self.index.reads_a_map(&reader) {
                continue;
            }
            let told = self.index.names_in(&reader).named;
            let mut both: Vec<String> = told
                .iter()
                .filter(|named| named.missing && named.duplicate)
                .map(|named| named.literal.text.clone())
                .collect();
            if both.len() == 2 && told.len() == 2 {
                // Two copies of the visitor may name the keys in either order.
                both.sort();
                pairs.insert(both);
            }
        }
        let (Some(pair), 1) = (pairs.first(), pairs.len()) else { return (None, None) };
        let texts: Vec<&str> = pair.iter().map(String::as_str).collect();
        // Another enum may hold the same two keys the other way round: the arrays must agree.
        let held = self.index.strings.arrays_holding(&texts, 2);
        if let Some((place, order)) = held.first()
            && held.iter().all(|(_, other)| other == order)
        {
            built.evidence.push(Evidence { what: "FIELDS array", address: *place });
            return (Some(order[0].to_owned()), Some(order[1].to_owned()));
        }
        if let Some((function, first)) = first_written(self.index, pair) {
            built.evidence.push(Evidence { what: "serializer", address: function });
            built.doubt(Confidence::Inferred, "the tag is the key a serializer of it writes first".to_owned());
            return (Some(pair[first].clone()), Some(pair[1 - first].clone()));
        }
        built.doubt(
            Confidence::Inferred,
            format!(
                "its visitor names the keys {} and {}: which is the tag was not read from the binary",
                pair[0], pair[1]
            ),
        );
        (None, None)
    }

    fn tagging(&self, name: &str, built: &mut Type) -> Tagging {
        let Some(text) = self.tag_text(name) else { return Tagging::External };
        built.evidence.push(Evidence { what: "tagging text", address: text.address });
        match text.kind {
            TagKind::Untagged => Tagging::Untagged,
            TagKind::Internal => Tagging::Internal { tag: self.tag_name(text) },
            TagKind::Adjacent => {
                let (tag, content) = self.tag_and_content(name, built);
                Tagging::Adjacent { tag, content }
            }
        }
    }

    /// The enum whose Rust name is `name`.
    pub fn named(&self, name: &str) -> Option<Type> {
        let carried: &[Carried] = self.carried.get(name).map_or(&[], Vec::as_slice);
        let mut built = Type::new(Kind::Enum, name);
        let tagging = self.tagging(name, &mut built);
        let mut placed: BTreeSet<&Carried> = BTreeSet::new();
        // An untagged enum has no list of variant names: one that fits is another enum's.
        let array = if tagging == Tagging::Untagged { None } else { self.array_of(name, &mut built) };
        if let Some(array) = array {
            built.evidence.push(Evidence { what: "VARIANTS array", address: array.place });
            for (at, wire) in array.names.iter().enumerate() {
                // `FooBar` and `Foo_Bar` look alike once case and `_` are dropped: the name
                // spelled the same wins, and two that only look alike are left apart.
                let alike: Vec<&Carried> =
                    carried.iter().filter(|carried| normalized(&carried.ident) == normalized(wire)).collect();
                let own = match alike.as_slice() {
                    [only] => Some(*only),
                    several => several.iter().copied().find(|carried| carried.ident == *wire),
                };
                placed.extend(own);
                let ident = own.map(|carried| carried.ident.clone());
                let payload = own.map_or(Payload::UnitOrNewtype, |carried| carried.payload.clone());
                built.variants.push(Variant::new(Some(at), Some(wire.clone()), ident, payload));
            }
        } else if carried.is_empty() && tagging == Tagging::External {
            return None;
        } else if tagging == Tagging::Untagged {
            built.notes.push(
                "an untagged enum has no variant names on the wire: only variants with a struct or tuple payload are shown".to_owned(),
            );
        } else {
            built.notes.push(NO_LIST.to_owned());
        }
        for carried in carried.iter().filter(|carried| !placed.contains(carried)) {
            built.variants.push(Variant::new(None, None, Some(carried.ident.clone()), carried.payload.clone()));
        }
        built.tagging = Some(tagging);
        built.reaches = carried.iter().map(|carried| format!("{name}::{}", carried.ident)).collect();
        Some(built)
    }

    /// The enum that owns the list of names at `place`, when no named enum does.
    pub fn listed(array: &VariantArray) -> Type {
        let mut built = Type::new(Kind::Enum, &unnamed(&array.names));
        built.evidence.push(Evidence { what: "VARIANTS array", address: array.place });
        built.tagging = Some(Tagging::External);
        built.variants = array
            .names
            .iter()
            .enumerate()
            .map(|(at, name)| Variant::new(Some(at), Some(name.clone()), None, Payload::UnitOrNewtype))
            .collect();
        built.notes.push("its Rust name is not in the binary: it is shown by its first variants".to_owned());
        built
    }

    /// Every enum: the named ones, then the lists of names no named enum owns.
    pub fn all(&self) -> Vec<Type> {
        let mut built: Vec<Type> = self.names().iter().filter_map(|name| self.named(name)).collect();
        let cited = |found: &Type| {
            found
                .evidence
                .iter()
                .filter(|evidence| evidence.what == "VARIANTS array")
                .map(|evidence| evidence.address)
                .collect::<Vec<_>>()
        };
        let owned: BTreeSet<u64> = built.iter().flat_map(cited).collect();
        // A list repeated in another codegen unit is the same enum.
        let mut lists: BTreeSet<&Vec<String>> =
            self.arrays.iter().filter(|array| owned.contains(&array.place)).map(|array| &array.names).collect();
        for array in &self.arrays {
            if lists.insert(&array.names) {
                built.push(Self::listed(array));
            }
        }
        built
    }

    /// Starts of the functions that read the enum `built`: those given its list of names, those
    /// loading its tagging text and those using its visitor. The visitors of its payload
    /// variants read those variants.
    pub fn functions(&self, built: &Type) -> Vec<u64> {
        let named: Vec<&Vec<String>> = self
            .arrays
            .iter()
            .filter(|array| {
                built
                    .evidence
                    .iter()
                    .any(|evidence| evidence.what == "VARIANTS array" && evidence.address == array.place)
            })
            .map(|array| &array.names)
            .collect();
        let mut functions: BTreeSet<u64> = self
            .arrays
            .iter()
            .filter(|array| named.contains(&&array.names))
            .flat_map(|array| array.functions.iter().copied())
            .collect();
        functions.extend(self.readers(&built.name));
        functions.into_iter().collect()
    }
}
