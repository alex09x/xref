/*
 * XRef — serde type shapes: every visitor of the binary, found in one pass over its code
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ops::Range;

use rayon::prelude::*;

use super::code::Body;
use super::expect::{Expecting, parse};
use super::model::Kind;
use super::sites::{Message, Names, Positions, names, positions};
use super::strings::Strings;
use crate::image::Image;
use crate::scan::{Query, search};

/// One visitor function reading one type positionally.
#[derive(Clone, Debug)]
pub struct Shape {
    pub expecting: Expecting,
    /// The `&str` in data holding the expecting text.
    pub slot: u64,
    pub function: Range<u64>,
    pub positions: Positions,
}

/// How a text says an enum is tagged.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum TagKind {
    Internal,
    Adjacent,
    Untagged,
}

impl TagKind {
    const ALL: [(Self, &'static str); 3] = [
        (Self::Internal, "internally tagged enum "),
        (Self::Adjacent, "adjacently tagged enum "),
        (Self::Untagged, "data did not match any variant of untagged enum "),
    ];
}

/// A text naming an enum's tagging, and the code that loads it.
#[derive(Clone, Debug)]
pub struct TagText {
    pub kind: TagKind,
    /// The enum's Rust name.
    pub name: String,
    pub address: u64,
    /// `(function, instruction)` of each load.
    pub loads: Vec<(Range<u64>, u64)>,
}

/// A visitor's own name for what it reads (`struct Order`, `enum Action`, `struct variant
/// Action::Move`): the text of its `expecting`, which carries no field count.
#[derive(Clone, Debug)]
pub struct Titled {
    pub kind: Kind,
    pub name: String,
    pub address: u64,
    /// Functions that pass the visitor as the expected thing of an error: the code it is
    /// inlined into.
    pub readers: Vec<Range<u64>>,
}

/// Offset of the first method in a Rust vtable, after the drop function, the size and the
/// alignment.
const FIRST_METHOD: u64 = 0x18;
/// Functions a helper may call and still be one that only hands a name on.
const THIN: usize = 4;

/// Parse `KIND NAME` with nothing after it.
fn title(text: &str) -> Option<(Kind, &str)> {
    const KINDS: [(&str, Kind); 5] = [
        ("struct variant ", Kind::StructVariant),
        ("tuple variant ", Kind::TupleVariant),
        ("tuple struct ", Kind::TupleStruct),
        ("struct ", Kind::Struct),
        ("enum ", Kind::Enum),
    ];
    let (name, kind) = KINDS.iter().find_map(|(prefix, kind)| Some((text.strip_prefix(prefix)?, *kind)))?;
    let variant = matches!(kind, Kind::StructVariant | Kind::TupleVariant);
    let parts: Vec<&str> = name.split("::").collect();
    let plain = parts.iter().all(|part| identifier(part) == Some(*part));
    (plain && parts.len() == if variant { 2 } else { 1 }).then_some((kind, name))
}

/// Every `expecting` text of the image and the functions using the visitor it belongs to. A
/// tagging text is the `expecting` of its enum's visitor.
fn titles(strings: &Strings<'_>, taggings: &[TagText]) -> Vec<Titled> {
    let image = strings.image;
    let mut found: Vec<Titled> = taggings
        .iter()
        .map(|tagging| Titled {
            kind: Kind::Enum,
            name: tagging.name.clone(),
            address: tagging.address,
            readers: Vec::new(),
        })
        .collect();
    for prefix in ["struct ", "enum ", "tuple variant "] {
        for at in image.find(prefix.as_bytes()) {
            // `tuple struct X` and `struct variant X::Y` hold the shorter prefix inside them.
            for back in [0, 6] {
                let Some(address) = at.checked_sub(back).filter(|address| strings.is_start(*address)) else { continue };
                let parsed = strings.literal(address).and_then(title);
                if let Some((kind, name)) = parsed.filter(|_| !found.iter().any(|known| known.address == address)) {
                    found.push(Titled { kind, name: name.to_owned(), address, readers: Vec::new() });
                }
            }
        }
    }
    found.sort_by_key(|titled| titled.address);
    let loads = search(image, &Query::Ref(found.iter().map(|titled| titled.address).collect()));
    // The function writing a title is its visitor's `expecting`; a vtable naming that function
    // is the visitor seen as `&dyn Expected`.
    let mut loaders: HashMap<u64, Vec<usize>> = HashMap::new();
    for hit in &loads {
        let titled = hit.memory.and_then(|address| found.binary_search_by_key(&address, |titled| titled.address).ok());
        if let Some(at) = titled {
            loaders.entry(hit.function.start).or_default().push(at);
        }
    }
    let mut tables: BTreeMap<u64, &Vec<usize>> = BTreeMap::new();
    for (place, target) in &image.pointers {
        if let (Some(named), Some(table)) = (loaders.get(target), place.checked_sub(FIRST_METHOD)) {
            tables.insert(table, named);
        }
    }
    let mut readers: Vec<Vec<Range<u64>>> = vec![Vec::new(); found.len()];
    for hit in search(image, &Query::Ref(tables.keys().copied().collect())) {
        for at in hit.memory.and_then(|address| tables.get(&address)).into_iter().flat_map(|named| named.iter()) {
            if !readers[*at].contains(&hit.function) {
                readers[*at].push(hit.function.clone());
            }
        }
    }
    for (titled, readers) in found.iter_mut().zip(readers) {
        titled.readers = readers;
    }
    found
}

pub struct Index<'a> {
    pub image: &'a Image,
    pub strings: Strings<'a>,
    /// Every positional visitor, ordered by type and function.
    pub shapes: Vec<Shape>,
    /// Indices into `shapes`, by the start of the visitor function.
    hosted: HashMap<u64, Vec<usize>>,
    /// Instructions loading a serde message text, by the start of their function.
    sites: BTreeMap<u64, Vec<(u64, Message)>>,
    /// Addresses of the message texts (and of the length byte rustc may put before one).
    pub messages: Vec<u64>,
    pub taggings: Vec<TagText>,
    pub titles: Vec<Titled>,
    /// Indices into `titles` of the struct and variant visitors a function names, by its start.
    titled_at: HashMap<u64, Vec<usize>>,
}

/// A function and its uses of expecting texts: the address of each instruction and of the slot
/// it loads.
type Uses = (Range<u64>, Vec<(u64, u64)>);

/// What a referenced address is.
#[derive(Clone)]
enum Target {
    Expecting(Expecting),
    Message(Message),
    Tagging(usize),
}

fn identifier(text: &str) -> Option<&str> {
    let end = text.find(|c: char| !(c.is_alphanumeric() || c == '_')).unwrap_or(text.len());
    (end > 0 && text.starts_with(|c: char| c.is_alphabetic() || c == '_')).then(|| &text[..end])
}

/// The tagging texts of the image: their kind, the enum they name and their address.
fn tagging_texts(strings: &Strings<'_>) -> Vec<TagText> {
    let mut found = Vec::new();
    for (kind, prefix) in TagKind::ALL {
        for address in strings.image.find(prefix.as_bytes()) {
            let name = strings.literal(address).and_then(|text| identifier(text.strip_prefix(prefix)?));
            if let Some(name) = name {
                found.push(TagText { kind, name: name.to_owned(), address, loads: Vec::new() });
            }
        }
    }
    found
}

impl<'a> Index<'a> {
    pub fn new(image: &'a Image) -> Self {
        let strings = Strings::new(image);
        let mut targets: BTreeMap<u64, Target> = BTreeMap::new();
        for slot in &strings.slots {
            let text = strings.text(slot);
            if let Some(expecting) = parse(text) {
                targets.insert(slot.place, Target::Expecting(expecting));
            }
        }
        let mut messages = Vec::new();
        for (message, text) in Message::ALL {
            for at in image.find(text.as_bytes()) {
                // Current rustc stores a format template with a length byte before each piece.
                for address in [Some(at), at.checked_sub(1)].into_iter().flatten() {
                    targets.entry(address).or_insert(Target::Message(message));
                    messages.push(address);
                }
            }
        }
        // Older rustc keeps a format template as an array of `&str` pieces: code loads the array,
        // whose first slot points at the text.
        let pieces: BTreeMap<u64, Message> = Message::ALL
            .iter()
            .flat_map(|(message, text)| image.find(text.as_bytes()).into_iter().map(move |at| (at, *message)))
            .collect();
        for slot in &strings.slots {
            if let Some(message) = pieces.get(&slot.target) {
                targets.entry(slot.place).or_insert(Target::Message(*message));
                messages.push(slot.place);
            }
        }
        messages.sort_unstable();
        messages.dedup();
        let mut taggings = tagging_texts(&strings);
        for (at, tagging) in taggings.iter().enumerate() {
            targets.entry(tagging.address).or_insert(Target::Tagging(at));
        }

        let hits = search(image, &Query::Ref(targets.keys().copied().collect()));
        let mut by_function: BTreeMap<u64, Uses> = BTreeMap::new();
        let mut sites: BTreeMap<u64, Vec<(u64, Message)>> = BTreeMap::new();
        for hit in &hits {
            let Some(address) = hit.memory else { continue };
            match targets.get(&address) {
                Some(Target::Expecting(_)) => {
                    let uses =
                        by_function.entry(hit.function.start).or_insert_with(|| (hit.function.clone(), Vec::new()));
                    uses.1.push((hit.ip, address));
                }
                Some(Target::Message(message)) => sites.entry(hit.function.start).or_default().push((hit.ip, *message)),
                Some(Target::Tagging(at)) => taggings[*at].loads.push((hit.function.clone(), hit.ip)),
                None => {}
            }
        }

        let functions: Vec<&Uses> = by_function.values().collect();
        let mut shapes: Vec<Shape> = functions
            .par_iter()
            .flat_map_iter(|(function, uses)| {
                let body = Body::new(image, function);
                let mut by_slot: BTreeMap<u64, Vec<usize>> = BTreeMap::new();
                for (ip, slot) in uses {
                    if let Some(at) = body.at(*ip) {
                        by_slot.entry(*slot).or_default().push(at);
                    }
                }
                let mut found = Vec::new();
                for (slot, at) in by_slot {
                    let Some(Target::Expecting(expecting)) = targets.get(&slot) else { continue };
                    found.push(Shape {
                        expecting: expecting.clone(),
                        slot,
                        function: function.clone(),
                        positions: positions(&body, &at),
                    });
                }
                found
            })
            .collect();
        shapes.sort_by(|a, b| a.expecting.cmp(&b.expecting).then(a.function.start.cmp(&b.function.start)));
        let mut hosted: HashMap<u64, Vec<usize>> = HashMap::new();
        for (at, shape) in shapes.iter().enumerate() {
            hosted.entry(shape.function.start).or_default().push(at);
        }
        let titles = titles(&strings, &taggings);
        let mut titled_at: HashMap<u64, Vec<usize>> = HashMap::new();
        for (at, titled) in titles.iter().enumerate().filter(|(_, titled)| titled.kind != Kind::Enum) {
            for reader in &titled.readers {
                titled_at.entry(reader.start).or_default().push(at);
            }
        }
        Self { image, strings, shapes, hosted, sites, messages, taggings, titles, titled_at }
    }

    /// How many types the function at `start` reads: those whose positional visitor it holds
    /// and those whose visitor it names.
    pub fn hosts(&self, start: u64) -> usize {
        let mut names: BTreeSet<&str> =
            self.types_in(start).into_iter().map(|expecting| expecting.name.as_str()).collect();
        names.extend(self.titled_at.get(&start).into_iter().flatten().map(|at| self.titles[*at].name.as_str()));
        names.len()
    }

    /// The types named by a visitor's `expecting` alone: no positional visitor of them exists.
    pub fn keyed_only(&self) -> impl Iterator<Item = &Titled> {
        self.titles.iter().filter(|titled| {
            let from = self
                .shapes
                .partition_point(|shape| (shape.expecting.kind, &shape.expecting.name) < (titled.kind, &titled.name));
            !self
                .shapes
                .get(from)
                .is_some_and(|shape| shape.expecting.kind == titled.kind && shape.expecting.name == titled.name)
        })
    }

    /// Functions using the visitor that calls itself `kind name`.
    pub fn readers_of(&self, kind: Kind, name: &str) -> impl Iterator<Item = &Range<u64>> {
        self.titles
            .iter()
            .filter(move |titled| titled.kind == kind && titled.name == name)
            .flat_map(|titled| &titled.readers)
    }

    /// The visitors of the type named by `expecting`.
    pub fn shapes_of(&self, expecting: &Expecting) -> &[Shape] {
        let from = self.shapes.partition_point(|shape| shape.expecting < *expecting);
        let len = self.shapes[from..].iter().take_while(|shape| shape.expecting == *expecting).count();
        &self.shapes[from..from + len]
    }

    /// Every distinct type a positional visitor reads.
    pub fn types(&self) -> Vec<&Expecting> {
        let mut types: Vec<&Expecting> = self.shapes.iter().map(|shape| &shape.expecting).collect();
        types.dedup();
        types
    }

    /// The types whose positional visitor is (or is inlined into) the function at `start`.
    pub fn types_in(&self, start: u64) -> Vec<&Expecting> {
        let mut types: Vec<&Expecting> =
            self.hosted.get(&start).into_iter().flatten().map(|at| &self.shapes[*at].expecting).collect();
        types.dedup();
        types
    }

    /// The serde message sites of `function`, as instruction indices of `body`.
    pub fn sites_in(&self, body: &Body) -> Vec<(usize, Message)> {
        self.sites
            .get(&body.function.start)
            .map(|sites| sites.iter().filter_map(|(ip, message)| Some((body.at(*ip)?, *message))).collect())
            .unwrap_or_default()
    }

    /// Whether `function` formats any `missing field` or `duplicate field` message.
    pub fn reads_a_map(&self, function: &Range<u64>) -> bool {
        self.sites.get(&function.start).is_some_and(|sites| {
            sites.iter().any(|(_, message)| matches!(message, Message::MissingField | Message::DuplicateField))
        })
    }

    /// Whether the function at `start` formats such a message, itself or in a function it
    /// calls: `Error::missing_field` kept out of line. A name passed to it is reported, not
    /// written.
    pub fn reports_a_field(&self, start: u64) -> bool {
        let formats = |start: u64| self.image.function_at(start).is_some_and(|function| self.reads_a_map(&function));
        formats(start) || super::code::calls(self.image, start).into_iter().any(formats)
    }

    /// Whether `function` loads names and hands them to a function that reports a missing or a
    /// duplicate field: a map visitor built by an older rustc, which keeps those messages out of
    /// line in serde's error methods.
    pub fn reports_by_call(&self, function: &Range<u64>) -> bool {
        self.strings.names_loaded_in(function.start) > 0
            && super::code::calls(self.image, function.start).into_iter().any(|target| self.reports_a_field(target))
    }

    /// Whether the function at `start` reports a `missing field` for a name it is given:
    /// `Error::missing_field` kept out of line, or the derive's helper that calls it. Such a
    /// function formats the message and names no field itself.
    pub fn reports_missing(&self, start: u64) -> bool {
        let takes_the_name = |start: u64| {
            let only = self.sites.get(&start).is_some_and(|sites| {
                !sites.is_empty() && sites.iter().all(|(_, message)| *message == Message::MissingField)
            });
            only && self.image.function_at(start).is_some_and(|function| self.names_in(&function).named.is_empty())
        };
        if self.sites.contains_key(&start) {
            return takes_the_name(start);
        }
        let called = super::code::calls(self.image, start);
        called.len() <= THIN && called.into_iter().any(takes_the_name)
    }

    /// Field names the visitor `function` mentions.
    pub fn names_in(&self, function: &Range<u64>) -> Names {
        let body = Body::new(self.image, function);
        names(&body, &self.strings, &self.sites_in(&body), &self.messages)
    }

    /// Functions with a site of `message`.
    pub fn functions_with(&self, message: Message) -> Vec<Range<u64>> {
        self.sites
            .iter()
            .filter(|(_, sites)| sites.iter().any(|(_, found)| *found == message))
            .filter_map(|(start, _)| self.image.function_at(*start))
            .collect()
    }
}
