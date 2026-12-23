/*
 * XRef — serde type shapes: what a newtype variant carries, by the visitors its arm reaches
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! The arm of a newtype variant calls the deserializer of what the variant carries. When that
//! is a std type (`Vec<(String, u64)>`, a map, a number) no derive names it, but serde's own
//! visitor for it goes as `&dyn Expected` into the error of a wrong input. So the code loads the
//! visitor's vtable, and the vtable's `fmt` writes what the visitor's `expecting` says:
//!
//! ```text
//! lea rsi, [<VecVisitor<T> as Expected> vtable]   ; fmt writes "a sequence"
//! call invalid_type
//! ```
//!
//! The texts an arm reaches, in the order its calls go, give the shape: `a sequence`, `a tuple of
//! size 2`, `a string`, `u64`. Code that nearly every arm reaches belongs to the match (the error
//! exits, the drop of the value) and is left out.

use std::collections::{HashMap, HashSet};

use iced_x86::{Code, FlowControl};

use crate::graph::{CallGraph, call_target, vtable_methods};
use crate::image::{Image, Slot};
use crate::literal_len::literal_at_tail;
use crate::schema::expect::is_path;
use crate::schema::model::{Expect, Payload, Variant};
use crate::schema::strings::listing;

/// Calls below an arm that are followed.
const DEPTH: usize = 10;
/// Functions looked at behind one arm.
const BUDGET: usize = 512;
/// Call sites a function may have and still be followed.
const FAN_IN: usize = 24;
/// Texts kept for one arm.
const KEPT: usize = 12;
/// Longest phrase of a visitor of the program's own taken for one.
const PHRASE: usize = 64;
/// Longest `fmt` of a visitor looked into, in bytes: it writes one text.
const SHORT: u64 = 256;
/// A function that more than `SHARED` in `OF` of the arms reach belongs to the match.
const SHARED: usize = 3;
const OF: usize = 4;

/// What serde's visitors for std types write, whole.
const WHOLE: [&str; 32] = [
    "unit",
    "a boolean",
    "a character",
    "a string",
    "a borrowed string",
    "a byte array",
    "a borrowed byte array",
    "byte array",
    "option",
    "a sequence",
    "a map",
    "an empty array",
    "path string",
    "os string",
    "a Duration",
    "i8",
    "i16",
    "i32",
    "i64",
    "i128",
    "isize",
    "u8",
    "u16",
    "u32",
    "u64",
    "u128",
    "usize",
    "f32",
    "f64",
    "IP address",
    "socket address",
    "a JSON number",
];
/// Visitor texts with a count or a type after them.
const COUNTED: [&str; 3] = ["a tuple of size ", "an array of length ", "a nonzero "];
/// The texts of derived visitors, with the Rust name after them.
const DERIVED: [&str; 4] = ["struct ", "tuple struct ", "unit struct ", "enum "];

/// Whether `text` is what a visitor expects: one of serde's own, a derived one, or a phrase as
/// `expecting` is written (`an integer or a string`).
pub fn is_visitor_text(text: &str) -> bool {
    let counted = |rest: &str| !rest.is_empty() && rest.len() <= 8 && rest.chars().all(|c| c.is_ascii_alphanumeric());
    let phrase = (text.starts_with("a ") || text.starts_with("an "))
        && text.len() <= PHRASE
        && text.chars().all(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | ',' | '_' | ':' | '(' | ')'));
    WHOLE.contains(&text)
        || COUNTED.iter().any(|prefix| text.strip_prefix(prefix).is_some_and(counted))
        || DERIVED.iter().any(|prefix| text.strip_prefix(prefix).is_some_and(is_path))
        || phrase && !text.ends_with(' ')
}

/// What one function shows: the visitor texts of the vtables it loads, and the functions it
/// calls or jumps to, in code order.
#[derive(Default)]
struct Facts {
    texts: Vec<String>,
    callees: Vec<u64>,
}

/// Facts by function start and visitor texts by vtable, kept across matches.
pub struct Memo<'g> {
    graph: &'g CallGraph,
    facts: HashMap<u64, Facts>,
    vtables: HashMap<u64, Option<String>>,
}

/// The text the short function at `start` writes, also through one jump to another function.
fn written(image: &Image, start: u64) -> Option<String> {
    let mut at = start;
    for _ in 0..2 {
        let function = image.function_at(at).filter(|function| function.end - function.start <= SHORT)?;
        let code = listing(image, &function);
        let mut leas = code.iter().filter(|insn| insn.code() == Code::Lea_r64_m && insn.is_ip_rel_memory_operand());
        if let Some(text) = leas.find_map(|lea| literal_at_tail(image, &code, lea.ip(), function.start)) {
            return Some(text);
        }
        // `fmt` may go on to `expecting` through a pointer slot (`jmp qword ptr [slot]`).
        let jumps = code.iter().filter(|insn| {
            matches!(insn.flow_control(), FlowControl::UnconditionalBranch | FlowControl::IndirectBranch)
        });
        at = jumps.filter_map(|insn| call_target(image, insn)).find(|target| !function.contains(target))?;
    }
    None
}

/// The first piece of the format template at `at`, up to its first argument: a length byte and the
/// text, or, built by an older rustc, an array of `&str` pieces.
fn first_piece(image: &Image, at: u64) -> Option<String> {
    let (text, len) = match image.slot(at) {
        Some(Slot::Pointer(text)) => (text, usize::try_from(image.read_u64(at.checked_add(8)?)?).ok()?),
        _ => (at.checked_add(1)?, usize::from(*image.read(at, 1)?.first()?)),
    };
    let piece = std::str::from_utf8(image.read(text, len.min(PHRASE + 1))?).ok()?.trim_end();
    (piece.starts_with("a ") || piece.starts_with("an ")).then(|| piece.to_owned())
}

/// What a visitor that formats its text (`a hex string of {} bytes`) begins with.
fn formatted(image: &Image, start: u64) -> Option<String> {
    let function = image.function_at(start).filter(|function| function.end - function.start <= SHORT)?;
    let code = listing(image, &function);
    let mut leas = code.iter().filter(|insn| insn.code() == Code::Lea_r64_m && insn.is_ip_rel_memory_operand());
    leas.find_map(|lea| first_piece(image, lea.ip_rel_memory_address()))
}

/// The visitor text of the vtable at `at`: its one method writes it.
pub fn visitor_text(image: &Image, at: u64) -> Option<String> {
    let methods = vtable_methods(image, at);
    let [(24, method), ..] = methods.as_slice() else { return None };
    let whole = written(image, *method).filter(|text| is_visitor_text(text));
    whole.or_else(|| formatted(image, *method).filter(|text| is_visitor_text(text)))
}

impl<'g> Memo<'g> {
    pub fn new(graph: &'g CallGraph) -> Self {
        Self { graph, facts: HashMap::new(), vtables: HashMap::new() }
    }

    /// Whether the function at `start` is a helper many types share (an allocation, a
    /// formatter, the read of a string): its own texts count, and what it calls is not followed.
    fn shared(&self, start: u64) -> bool {
        self.graph.callers.get(&start).is_some_and(|sites| sites.len() > FAN_IN)
    }

    fn vtable(&mut self, image: &Image, at: u64) -> Option<String> {
        self.vtables.entry(at).or_insert_with(|| visitor_text(image, at)).clone()
    }

    fn facts(&mut self, image: &Image, start: u64) -> &Facts {
        if !self.facts.contains_key(&start) {
            let mut found = Facts::default();
            if let Some(function) = image.function_at(start) {
                for insn in listing(image, &function) {
                    if insn.code() == Code::Lea_r64_m && insn.is_ip_rel_memory_operand() {
                        found.texts.extend(self.vtable(image, insn.ip_rel_memory_address()));
                    } else if insn.flow_control() != FlowControl::Next
                        && let Some(target) = call_target(image, &insn).filter(|target| !function.contains(target))
                    {
                        found.callees.push(target);
                    }
                }
            }
            self.facts.insert(start, found);
        }
        &self.facts[&start]
    }

    /// The functions behind `roots`, depth first in the order of the calls, each once with the
    /// number of calls it is below the arm.
    fn walk(&mut self, image: &Image, roots: &[u64]) -> Vec<(u64, usize)> {
        let mut seen: HashSet<u64> = HashSet::new();
        let mut order = Vec::new();
        let mut pending: Vec<(u64, usize)> = roots.iter().rev().map(|root| (*root, 1)).collect();
        while let Some((start, depth)) = pending.pop() {
            if seen.len() >= BUDGET || !seen.insert(start) {
                continue;
            }
            order.push((start, depth));
            if depth < DEPTH && !self.shared(start) {
                let callees = self.facts(image, start).callees.clone();
                pending.extend(callees.into_iter().rev().map(|callee| (callee, depth + 1)));
            }
        }
        order
    }

    /// Give each unit or newtype variant whose arm reads no type of the binary what the visitors
    /// its arm reaches expect. `calls` holds the calls each arm reaches, by variant index.
    pub fn fill(&mut self, image: &Image, calls: &[Vec<u64>], variants: &mut [Variant]) {
        let open = |variant: &Variant| variant.payload == Payload::UnitOrNewtype && variant.reads.is_empty();
        let wanted: Vec<bool> = (0..calls.len())
            .map(|arm| variants.iter().any(|variant| variant.index == Some(arm) && open(variant)))
            .collect();
        if !wanted.contains(&true) {
            return;
        }
        let mut expects = self.of_arms(image, calls, &wanted);
        for variant in variants.iter_mut().filter(|variant| open(variant)) {
            if let Some(texts) = variant.index.and_then(|arm| expects.get_mut(arm)) {
                variant.expects = std::mem::take(texts);
            }
        }
    }

    /// For each arm whose `wanted` is set, the visitor texts it reaches through `calls`, without
    /// the functions most arms reach.
    fn of_arms(&mut self, image: &Image, calls: &[Vec<u64>], wanted: &[bool]) -> Vec<Vec<Expect>> {
        let walks: Vec<Vec<(u64, usize)>> = calls.iter().map(|roots| self.walk(image, roots)).collect();
        let mut reaching: HashMap<u64, usize> = HashMap::new();
        for walk in &walks {
            for (start, _) in walk {
                *reaching.entry(*start).or_default() += 1;
            }
        }
        let arms = calls.len();
        let common = |start: &u64| {
            let count = reaching.get(start).copied().unwrap_or(0);
            count > 1 && count * OF > arms * SHARED
        };
        let mut found = Vec::with_capacity(arms);
        for (walk, want) in walks.iter().zip(wanted) {
            let mut texts: Vec<Expect> = Vec::new();
            for (start, depth) in walk.iter().filter(|(start, _)| *want && !common(start)) {
                for text in &self.facts(image, *start).texts {
                    let next = Expect { text: text.clone(), depth: *depth };
                    if texts.len() < KEPT && !texts.contains(&next) {
                        texts.push(next);
                    }
                }
            }
            found.push(texts);
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use super::is_visitor_text;

    #[test]
    fn schema_visitor_texts_are_serdes_own() {
        let accepted = [
            "a sequence",
            "a map",
            "u64",
            "a tuple of size 2",
            "an array of length 32",
            "struct Order",
            "a map or a list",
        ];
        for text in accepted {
            assert!(is_visitor_text(text), "{text}");
        }
        for text in
            ["a tuple of size ", "struct with spaces", "variant identifier", "a line\nand more", "invalid length"]
        {
            assert!(!is_visitor_text(text), "{text}");
        }
    }
}
