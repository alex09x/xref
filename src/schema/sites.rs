/*
 * XRef — serde type shapes: what one visitor function says about its fields
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A derived visitor reports a short sequence with `invalid_length(i, &"struct X with N
//! elements")` for every field that has no default, and reports map errors with
//! ``missing field `name` `` and ``duplicate field `name` ``. The index is a constant in the
//! argument register before the text; the name is a literal loaded just before the message.

use std::collections::BTreeSet;

use super::code::{Body, Literal, argument_before};
use super::strings::{Strings, is_wire_name};

/// Blocks walked back from a message to the name each branch loads for it.
const BLOCKS_BACK: usize = 3;

/// Which message a site formats.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Message {
    MissingField,
    DuplicateField,
    UnknownVariant,
    UnknownField,
}

impl Message {
    pub const ALL: [(Self, &'static str); 4] = [
        (Self::MissingField, "missing field `"),
        (Self::DuplicateField, "duplicate field `"),
        (Self::UnknownVariant, "unknown variant `"),
        (Self::UnknownField, "unknown field `"),
    ];
}

/// Positions a visitor refuses to default, for one `... with N elements` text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Positions {
    pub required: BTreeSet<usize>,
    /// Uses of the text whose index constant was not found.
    pub unresolved: usize,
}

/// The index constants passed with the expecting text at each of `uses` (instruction indices).
pub fn positions(body: &Body, uses: &[usize]) -> Positions {
    let mut found = Positions::default();
    for &at in uses {
        let indices = argument_before(body.listing[at].op0_register())
            .and_then(|register| body.constants_at_call(at, register))
            .and_then(|values| values.into_iter().map(|value| usize::try_from(value).ok()).collect::<Option<Vec<_>>>());
        match indices {
            Some(indices) => found.required.extend(indices),
            None => found.unresolved += 1,
        }
    }
    found
}

/// A field name a visitor mentions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Named {
    pub literal: Literal,
    /// Named by a `missing field` message: required when read by key.
    pub missing: bool,
    /// Named by a `duplicate field` message: a field of this visitor.
    pub duplicate: bool,
    /// Addresses of the `lea`s that load the name for a message.
    pub loads: Vec<u64>,
    /// Those of them that load it for a `duplicate field` message.
    pub duplicates: Vec<u64>,
}

/// Names of one visitor function.
#[derive(Clone, Debug, Default)]
pub struct Names {
    pub named: Vec<Named>,
    /// A `missing field` message whose name was not found, so "not missing" proves nothing.
    pub missing_unresolved: bool,
    /// Wire-name literals of the function that no message names.
    pub loose: Vec<Literal>,
}

impl Names {
    fn record(&mut self, literal: Literal, message: Message) {
        let ip = literal.ip;
        let known = self.named.iter().position(|named| named.literal.text == literal.text);
        let index = known.unwrap_or_else(|| {
            self.named.push(Named {
                literal,
                missing: false,
                duplicate: false,
                loads: Vec::new(),
                duplicates: Vec::new(),
            });
            self.named.len() - 1
        });
        let entry = &mut self.named[index];
        entry.missing |= message == Message::MissingField;
        entry.duplicate |= message == Message::DuplicateField;
        if !entry.loads.contains(&ip) {
            entry.loads.push(ip);
        }
        if message == Message::DuplicateField && !entry.duplicates.contains(&ip) {
            entry.duplicates.push(ip);
        }
    }
}

/// The name literals that reach the message at `listing[at]`: the one loaded just before it, or,
/// when several arms share the message, the one each arm loads before jumping to it. With them,
/// whether every way to the message was followed back to a name.
fn names_reaching(body: &Body, strings: &Strings<'_>, at: usize, ignored: &[u64]) -> (Vec<Literal>, bool) {
    let usable = |literal: &Literal| literal.exact || is_wire_name(&literal.text);
    let mut reaching: Vec<Literal> = Vec::new();
    let mut every_way = true;
    let mut walked = BTreeSet::new();
    let mut pending = vec![(at, 0)];
    while let Some((from, depth)) = pending.pop() {
        if let Some(literal) = body.literal_before(strings, from, ignored).filter(usable) {
            if !reaching.contains(&literal) {
                reaching.push(literal);
            }
            continue;
        }
        let start = body.block_start(from);
        if !walked.insert(start) {
            continue;
        }
        let entries = body.entries_into(start);
        if depth == BLOCKS_BACK || entries.is_empty() {
            every_way = false;
            continue;
        }
        for entry in entries {
            let own = body.literal(strings, entry).filter(|literal| !ignored.contains(&literal.address)).filter(usable);
            match own {
                Some(literal) if !reaching.contains(&literal) => reaching.push(literal),
                Some(_) => {}
                None => pending.push((entry, depth + 1)),
            }
        }
    }
    (reaching, every_way)
}

/// Field names of the visitor `body`, from its `missing field` and `duplicate field` messages.
/// `sites` are the instructions loading a message text; `ignored` are the message texts.
pub fn names(body: &Body, strings: &Strings<'_>, sites: &[(usize, Message)], ignored: &[u64]) -> Names {
    let mut found = Names::default();
    for &(at, message) in sites {
        if !matches!(message, Message::MissingField | Message::DuplicateField) {
            continue;
        }
        let (reaching, every_way) = names_reaching(body, strings, at, ignored);
        if (reaching.is_empty() || !every_way) && message == Message::MissingField {
            found.missing_unresolved = true;
        }
        for literal in reaching {
            found.record(literal, message);
        }
    }
    for at in 0..body.listing.len() {
        let Some(literal) = body.literal(strings, at) else { continue };
        let known = found.named.iter().any(|named| named.literal.text == literal.text)
            || found.loose.iter().any(|loose| loose.text == literal.text);
        if !known && !ignored.contains(&literal.address) && is_wire_name(&literal.text) {
            found.loose.push(literal);
        }
    }
    found
}
