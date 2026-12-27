/*
 * XRef Code — Label and goto dependencies in slices
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! What a line of a listing reads and sets. A call can read and change the stack objects whose
//! address it gets.

use std::collections::{BTreeMap, HashMap, HashSet};

use crate::slice_parse::{extract_idents, pure_decl_ident, split_single_line_if};

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Effects {
    pub sets: Vec<String>,
    /// Set by a call, through a pointer, or only under the condition in the same line: an earlier
    /// value can still be there.
    pub may_set: Vec<String>,
    pub reads: Vec<String>,
}

/// How far behind an address on the stack its object goes, as far as a listing can tell.
const OBJECT: i64 = 24;

/// The stack slots of a listing and the variables that hold the address of one.
#[derive(Default)]
pub struct Stack {
    slots: BTreeMap<i64, String>,
    pointers: HashMap<String, Vec<i64>>,
}

/// `slot_28` is 0x28 above the stack pointer, `slot_m28` as far below the frame.
fn slot(name: &str) -> Option<i64> {
    let place = name.strip_prefix("slot_")?;
    match place.strip_prefix('m') {
        Some(below) => Some(-i64::from_str_radix(below, 16).ok()?),
        None => i64::from_str_radix(place, 16).ok(),
    }
}

/// The slots in `code` whose address is taken.
fn addresses(code: &str) -> Vec<i64> {
    let ends = |c: char| !(c.is_ascii_alphanumeric() || c == '_');
    code.split('&').skip(1).filter_map(|rest| slot(rest.split(ends).next()?)).collect()
}

/// `name = value;` with a plain name on the left, a type in front of it or not.
fn assigned(code: &str) -> Option<(String, &str)> {
    let (left, value) = code.strip_suffix(';')?.split_once(" = ")?;
    let plain = !left.contains(['*', '(', '[']) || left.contains(" *");
    (plain && !left.contains("->") && !left.starts_with(['*', '('])).then_some(())?;
    Some((extract_idents(left).pop()?, value.trim()))
}

impl Stack {
    pub fn of<'c>(code: impl Iterator<Item = &'c str> + Clone) -> Self {
        let mut stack = Self::default();
        for line in code.clone().filter(|line| line.contains("slot_")) {
            // Two calls can pass a value on in a part of the object that no line names.
            for start in addresses(line) {
                for at in (start..start + OBJECT).step_by(8) {
                    stack.slots.entry(at).or_insert_with(|| {
                        let below = if at < 0 { "m" } else { "" };
                        format!("slot_{below}{:x}", at.unsigned_abs())
                    });
                }
            }
            stack.slots.extend(extract_idents(line).into_iter().filter_map(|name| Some((slot(&name)?, name))));
            if let Some((name, value)) = assigned(line)
                && value.starts_with("&slot_")
            {
                stack.pointers.entry(name).or_default().extend(addresses(value));
            }
        }
        if stack.pointers.is_empty() {
            return stack;
        }
        // `v_5 = v_4;` copies the address.
        let copies: Vec<(String, &str)> = code.filter_map(assigned).collect();
        loop {
            let mut changed = false;
            for (name, value) in &copies {
                for at in stack.pointers.get(*value).cloned().unwrap_or_default() {
                    let known = stack.pointers.entry(name.clone()).or_default();
                    if !known.contains(&at) {
                        known.push(at);
                        changed = true;
                    }
                }
            }
            if !changed {
                return stack;
            }
        }
    }

    /// The slots of the objects at `starts`, with the objects whose address is in one of them.
    fn objects(&self, mut starts: Vec<i64>) -> Vec<String> {
        let (mut seen, mut names) = (HashSet::new(), Vec::new());
        while let Some(start) = starts.pop() {
            if !seen.insert(start) {
                continue;
            }
            for name in self.slots.range(start..start.saturating_add(OBJECT)).map(|(_, name)| name) {
                starts.extend(self.pointers.get(name).into_iter().flatten());
                names.push(name.clone());
            }
        }
        names
    }
}

const TYPES: [&str; 16] = [
    "i8", "u8", "i16", "u16", "i32", "u32", "unk32", "f32", "i64", "u64", "unk64", "f64", "i128", "u128", "usize",
    "isize",
];

/// `(u32)` or `(const u8 *)`, by the text in the parentheses.
fn is_cast(text: &str) -> bool {
    text.ends_with('*') || TYPES.contains(&text)
}

/// Whether `code` calls something: `name(`, or `(*(u64 *)(x + 8))(`. A cast is no call.
fn calls(code: &str) -> bool {
    let bytes = code.as_bytes();
    let mut open = Vec::new();
    let mut group = "";
    for (at, &byte) in bytes.iter().enumerate() {
        if byte == b'(' {
            let before = code[..at].trim_end();
            let word =
                before.rsplit(|c: char| !(c.is_ascii_alphanumeric() || "_$.:>".contains(c))).next().unwrap_or("");
            let named = !word.is_empty() && !["if", "while", "switch", "return", "for", "case"].contains(&word);
            if named || (before.ends_with(')') && !is_cast(group)) {
                return true;
            }
            open.push(at + 1);
        } else if byte == b')' {
            group = open.pop().map_or("", |start| &code[start..at]);
        }
    }
    false
}

/// The effects of the statement or condition `code`, which has no comments and no literals.
pub fn effects(code: &str, stack: &Stack) -> Effects {
    if let Some((cond, then)) = split_single_line_if(code) {
        let (mut all, mut inner) = (effects(cond, stack), effects(then, stack));
        all.may_set.append(&mut inner.sets);
        all.may_set.append(&mut inner.may_set);
        all.reads.append(&mut inner.reads);
        return all;
    }
    if pure_decl_ident(code).is_some() {
        return Effects::default();
    }
    let mut found = Effects::default();
    let mut stores = false;
    if let Some((left, value)) = code.strip_suffix(';').and_then(|text| text.split_once(" = ")) {
        let names = extract_idents(left);
        if let Some((name, _)) = assigned(code) {
            found.sets.push(name);
        } else if left.starts_with('(') && left.ends_with(')') && !left.contains('*') {
            // `(rax, rdx) = f();`
            found.sets = names;
        } else {
            stores = true;
            found.reads = names;
        }
        found.reads.extend(extract_idents(value));
    } else {
        found.reads = extract_idents(code);
    }
    let calls = calls(code);
    if calls || stores || code.contains('*') || code.contains('[') || code.contains("->") {
        let mut starts = addresses(code);
        starts.extend(found.reads.iter().filter_map(|name| stack.pointers.get(name)).flatten());
        if !starts.is_empty() {
            let objects = stack.objects(starts);
            if calls || stores {
                found.may_set.clone_from(&objects);
            }
            found.reads.extend(objects);
        }
    }
    found
}
