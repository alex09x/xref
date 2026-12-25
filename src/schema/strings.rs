/*
 * XRef — serde type shapes: string slices held in data and where each literal ends
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Rust packs string literals without terminators, so a literal's length is not in its bytes. It
//! is known in two ways: a `&str` kept in data is a relocated pointer followed by its length (the
//! elements of serde's `FIELDS` and `VARIANTS` arrays, and the `&"struct X with N elements"`
//! arguments), and a literal named by code ends where the next referenced datum begins.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::ops::Range;

use iced_x86::{Code, FlowControl, Instruction, Mnemonic, Register};
use rayon::prelude::*;

use crate::image::{Image, Slot};

/// Longest text read as one literal.
pub const MAX_TEXT: usize = 512;
/// Instructions after the load of a name within which the call it is an argument of comes.
const TO_CALL: usize = 6;
/// Instructions between two reads of one name that is compared by words.
const WORDS_APART: usize = 4;
/// Bytes one such read covers at most.
const WORD: u64 = 8;

/// A `&str` in data: `place` holds the pointer, `place + 8` the length.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StrSlot {
    pub place: u64,
    pub target: u64,
    pub len: usize,
}

/// A `lea` that loads a name together with its length (`lea rsi, [name]; mov edx, 8`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyLoad {
    /// Start of the function holding the `lea`.
    pub function: u64,
    pub ip: u64,
    /// The function the name is passed to, when the call after the load is a direct one.
    pub callee: Option<u64>,
}

/// A text a derived `Debug` prints from: the type's name, then its field names in declaration
/// order, one space apart (`Sample count stamp flag`). rustc 1.101 passes it to `core::fmt` with
/// the fields; before, it passed an array of the names.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct DebugText {
    pub address: u64,
    pub fields: Vec<String>,
}

impl DebugText {
    /// The type `text` names and its fields, when it reads as such a text.
    fn read(address: u64, text: &str) -> Option<(String, Self)> {
        let mut words = text.split(' ');
        let name = words.next().filter(|name| name.starts_with(char::is_uppercase))?;
        let fields: Vec<String> = words.map(str::to_owned).collect();
        let named = |word: &str| !word.is_empty() && word.chars().all(|c| c.is_alphanumeric() || c == '_');
        let reads = !fields.is_empty() && named(name) && fields.iter().all(|field| named(field));
        reads.then(|| (name.to_owned(), Self { address, fields }))
    }
}

pub struct Strings<'a> {
    pub image: &'a Image,
    /// Every `&str` in data, by place.
    pub slots: Vec<StrSlot>,
    /// Indices into `slots`, ordered by the text they hold.
    by_text: Vec<usize>,
    /// Addresses named by code or by a relocation, sorted: where a datum starts.
    starts: Vec<u64>,
    /// Loads of a name with its length, by the name, ordered by address.
    keys: HashMap<String, Vec<KeyLoad>>,
    /// How many of those loads each function holds, by its start.
    written: HashMap<u64, usize>,
    /// The texts derived `Debug`s print from, by the type's name.
    debug: HashMap<String, BTreeSet<DebugText>>,
}

fn printable(text: &str) -> bool {
    !text.is_empty() && !text.chars().any(char::is_control)
}

/// A name as serde writes one on the wire: no spaces, at most 64 bytes.
pub fn is_wire_name(text: &str) -> bool {
    (1..=64).contains(&text.len())
        && text.chars().all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | '$' | '@' | '/' | ':'))
}

/// The literal the `lea` at `listing[at]` loads when an immediate length goes with it.
pub fn exact_literal(image: &Image, listing: &[Instruction], at: usize) -> Option<String> {
    let lea = listing.get(at)?;
    if lea.code() != Code::Lea_r64_m || !lea.is_ip_rel_memory_operand() {
        return None;
    }
    crate::literal_len::literal_at(image, listing, lea.ip())
        .or_else(|| crate::variant_names::stacked_literal(image, listing, at))
}

/// Index of the call the name loaded at `listing[at]` is an argument of: the first one after
/// the load, with no jump before it.
fn receiver(listing: &[Instruction], at: usize) -> Option<usize> {
    let call = (at + 1..listing.len()).take(TO_CALL).find(|next| listing[*next].flow_control() != FlowControl::Next)?;
    matches!(listing[call].flow_control(), FlowControl::Call | FlowControl::IndirectCall).then_some(call)
}

/// Whether the call at `listing[call]` compares the name it is given with a key that was read.
/// A deserializer matches the key that way, and writes nothing:
///
/// ```text
/// lea rsi, [sortedKeys]; mov edx, 0xa; call bcmp
/// test eax, eax
/// ```
///
/// The call goes to `bcmp` or `memcmp`; where those are linked into the binary and have no
/// name, it returns an `int` that is tested at once, which no write of a key does.
fn compares(image: &Image, listing: &[Instruction], call: usize) -> bool {
    let import = if listing[call].is_ip_rel_memory_operand() {
        match image.slot(listing[call].ip_rel_memory_address()) {
            Some(Slot::Import(name)) => Some(name),
            _ => None,
        }
    } else {
        crate::scan::branch_target(&listing[call]).and_then(|target| crate::runtime::plt_import(image, target))
    };
    let int_tested = listing.get(call + 1).is_some_and(|test| {
        test.mnemonic() == Mnemonic::Test
            && test.op0_register() == Register::EAX
            && test.op1_register() == Register::EAX
    });
    import.map_or(int_tested, |name| matches!(name, "bcmp" | "memcmp"))
}

/// The functions that put a name they are given into a JSON Schema as a property: they load
/// both `properties` and `required`. A generator of a type's schema passes each field name to
/// one, in declaration order, as a serializer passes it to the write of a key.
fn property_inserters(keys: &HashMap<String, Vec<KeyLoad>>) -> HashSet<u64> {
    let loaders =
        |text: &str| -> HashSet<u64> { keys.get(text).into_iter().flatten().map(|load| load.function).collect() };
    loaders("properties").intersection(&loaders("required")).copied().collect()
}

/// What one function names: every address, every name it loads with a length to be written as a
/// key, and every text of a derived `Debug`.
type Named = (Vec<u64>, Vec<(String, KeyLoad)>, Vec<(String, DebugText)>);

fn named_by(image: &Image, function: &Range<u64>) -> Named {
    let listing = listing(image, function);
    let mut addresses = Vec::new();
    let mut keys = Vec::new();
    let mut debug = Vec::new();
    // The last read of data that is no `lea`: its index and the address read.
    let mut read: Option<(usize, u64)> = None;
    for (at, instruction) in listing.iter().enumerate() {
        if !instruction.is_ip_rel_memory_operand() {
            continue;
        }
        let address = instruction.ip_rel_memory_address();
        // A name compared by words is read at its start and again inside it, with no branch
        // between the two. The second address begins nothing:
        //
        //   xor eax, dword ptr [name]; xor cl, byte ptr [name+4]; or eax, ecx; jne next
        let reads = instruction.mnemonic() != Mnemonic::Lea;
        let inside = reads
            && read.is_some_and(|(before, start)| {
                let straight =
                    listing[before + 1..at].iter().all(|between| between.flow_control() == FlowControl::Next);
                straight && at - before <= WORDS_APART && (1..=WORD).contains(&address.wrapping_sub(start))
            });
        if reads {
            read = Some((at, address));
        }
        if !inside {
            addresses.push(address);
        }
        // A name stored on the stack with its length is one argument of a message, not a key
        // passed to a write: only a load into registers counts.
        let passed = (instruction.code() == Code::Lea_r64_m)
            .then(|| crate::literal_len::literal_at(image, &listing, instruction.ip()))
            .flatten();
        let Some(text) = passed else { continue };
        debug.extend(DebugText::read(address, &text));
        if !is_wire_name(&text) {
            continue;
        }
        let call = receiver(&listing, at);
        if !call.is_some_and(|call| compares(image, &listing, call)) {
            let callee = call.and_then(|call| crate::scan::branch_target(&listing[call]));
            keys.push((text, KeyLoad { function: function.start, ip: instruction.ip(), callee }));
        }
    }
    (addresses, keys, debug)
}

/// Instructions of `function` in address order.
pub fn listing(image: &Image, function: &Range<u64>) -> Vec<Instruction> {
    let mut listing = Vec::new();
    if let Some(code) = image.code(function) {
        crate::scan::decode(code, function.start, |instruction| listing.push(*instruction));
    }
    listing
}

impl<'a> Strings<'a> {
    pub fn new(image: &'a Image) -> Self {
        let slots: Vec<StrSlot> = image
            .pointers
            .iter()
            .filter_map(|&(place, target)| {
                let length_at = place.checked_add(8)?;
                if image.slot(length_at).is_some() {
                    return None;
                }
                let len = usize::try_from(image.read_u64(length_at)?).ok().filter(|n| (1..=MAX_TEXT).contains(n))?;
                let text = std::str::from_utf8(image.read(target, len)?).ok()?;
                printable(text).then_some(StrSlot { place, target, len })
            })
            .collect();
        let mut by_text: Vec<usize> = (0..slots.len()).collect();
        let bytes = |index: &usize| image.read(slots[*index].target, slots[*index].len).unwrap_or_default();
        by_text.sort_by(|a, b| bytes(a).cmp(bytes(b)).then(a.cmp(b)));
        let named: Vec<Named> = image.functions.par_iter().map(|function| named_by(image, function)).collect();
        let mut starts: Vec<u64> = image.pointers.iter().map(|&(_, target)| target).collect();
        let mut keys: HashMap<String, Vec<KeyLoad>> = HashMap::new();
        let mut debug: HashMap<String, BTreeSet<DebugText>> = HashMap::new();
        for (addresses, loads, texts) in named {
            starts.extend(addresses);
            for (name, text) in texts {
                debug.entry(name).or_default().insert(text);
            }
            for (text, load) in loads {
                keys.entry(text).or_default().push(load);
            }
        }
        starts.par_sort_unstable();
        starts.dedup();
        let inserters = property_inserters(&keys);
        if !inserters.is_empty() {
            for loads in keys.values_mut() {
                loads.retain(|load| !load.callee.is_some_and(|callee| inserters.contains(&callee)));
            }
        }
        let mut written: HashMap<u64, usize> = HashMap::new();
        for load in keys.values().flatten() {
            *written.entry(load.function).or_default() += 1;
        }
        Self { image, slots, by_text, starts, keys, written, debug }
    }

    /// The texts the derived `Debug` of a type named `name` prints from, ordered by address.
    pub fn debug_texts(&self, name: &str) -> impl Iterator<Item = &DebugText> {
        self.debug.get(name).into_iter().flatten()
    }

    /// Every load of the name `text` with its length, ordered by address.
    pub fn key_loads(&self, text: &str) -> &[KeyLoad] {
        self.keys.get(text).map_or(&[], Vec::as_slice)
    }

    /// Every name each of `functions` loads with a length, by the function, in address order.
    pub fn loads_in(&self, functions: &HashSet<u64>) -> HashMap<u64, Vec<(u64, &str)>> {
        let mut found: HashMap<u64, Vec<(u64, &str)>> = HashMap::new();
        for (text, loads) in &self.keys {
            for load in loads.iter().filter(|load| functions.contains(&load.function)) {
                found.entry(load.function).or_default().push((load.ip, text.as_str()));
            }
        }
        for loads in found.values_mut() {
            loads.sort_unstable();
        }
        found
    }

    /// How many names the function at `function` loads with a length, whatever the names.
    pub fn names_loaded_in(&self, function: u64) -> usize {
        self.written.get(&function).copied().unwrap_or(0)
    }

    pub fn text(&self, slot: &StrSlot) -> &'a str {
        self.image.read(slot.target, slot.len).and_then(|bytes| std::str::from_utf8(bytes).ok()).unwrap_or_default()
    }

    /// The `&str` whose pointer is at `place`.
    pub fn slot_at(&self, place: u64) -> Option<&StrSlot> {
        self.slots.binary_search_by_key(&place, |slot| slot.place).ok().map(|index| &self.slots[index])
    }

    /// Every `&str` in data holding exactly `text`.
    pub fn slots_named(&self, text: &str) -> impl Iterator<Item = &StrSlot> {
        let key =
            |index: &usize| self.image.read(self.slots[*index].target, self.slots[*index].len).unwrap_or_default();
        let from = self.by_text.partition_point(|index| key(index) < text.as_bytes());
        self.by_text[from..]
            .iter()
            .take_while(move |index| key(index) == text.as_bytes())
            .map(|index| &self.slots[*index])
    }

    /// Whether code or a relocation names `address`.
    pub fn is_start(&self, address: u64) -> bool {
        self.starts.binary_search(&address).is_ok()
    }

    /// The literal starting at `address`: its bytes up to the next named address.
    pub fn literal(&self, address: u64) -> Option<&'a str> {
        let next = self.starts.partition_point(|start| *start <= address);
        let limit = address.checked_add(u64::try_from(MAX_TEXT).ok()?)?;
        let end = self.starts.get(next).copied().unwrap_or(limit).min(limit);
        let len = usize::try_from(end.checked_sub(address)?).ok()?;
        let bytes = self.image.read(address, len).or_else(|| {
            // The literal is the last datum of its segment: read what the segment still holds.
            (1..len).rev().find_map(|shorter| self.image.read(address, shorter))
        })?;
        let text = std::str::from_utf8(bytes).ok()?;
        printable(text).then_some(text)
    }

    /// Runs of `count` consecutive `&str` elements (16 bytes apart) that hold every text of
    /// `names` and nothing twice, whose first element is named by code: a `FIELDS` or `VARIANTS`
    /// array. Each run is returned as its texts in order.
    pub fn arrays_holding(&self, names: &[&str], count: usize) -> Vec<(u64, Vec<&'a str>)> {
        let Some(first) = names.first() else { return Vec::new() };
        let span = |elements: usize| u64::try_from(elements).ok().and_then(|n| n.checked_mul(16));
        let mut found: Vec<(u64, Vec<&'a str>)> = Vec::new();
        for anchor in self.slots_named(first) {
            for before in 0..count {
                let Some(start) = span(before).and_then(|offset| anchor.place.checked_sub(offset)) else { continue };
                if !self.is_start(start) || found.iter().any(|(place, _)| *place == start) {
                    continue;
                }
                let texts: Option<Vec<&str>> = (0..count)
                    .map(|element| self.slot_at(start.checked_add(span(element)?)?).map(|slot| self.text(slot)))
                    .collect();
                let Some(texts) = texts else { continue };
                let distinct = texts.iter().enumerate().all(|(at, text)| !texts[..at].contains(text));
                if distinct && names.iter().all(|name| texts.contains(name)) {
                    found.push((start, texts));
                }
            }
        }
        found.sort_by_key(|(place, _)| *place);
        found
    }

    /// The `&str` elements from `start` on, at most `limit`, ending before the next array that
    /// code names.
    pub fn array_at(&self, start: u64, limit: usize) -> Vec<&'a str> {
        let mut texts = Vec::new();
        let mut place = start;
        while texts.len() < limit {
            let Some(slot) = self.slot_at(place) else { break };
            if place != start && self.is_start(place) {
                break;
            }
            texts.push(self.text(slot));
            let Some(next) = place.checked_add(16) else { break };
            place = next;
        }
        texts
    }
}

#[cfg(test)]
mod tests {
    use super::DebugText;

    #[test]
    fn a_derived_debug_text_is_a_type_and_its_fields() {
        let read = |text| DebugText::read(0x10, text).map(|(name, text)| (name, text.fields));
        assert_eq!(
            read("Sample count stamp_2"),
            Some(("Sample".to_owned(), vec!["count".to_owned(), "stamp_2".to_owned()]))
        );
        // A message, a type without fields and a text with a gap are none.
        for text in ["invalid value", "Sample", "Sample  count", "Sample count, stamp", ""] {
            assert_eq!(read(text), None, "{text}");
        }
    }
}
