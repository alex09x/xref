/*
 * XRef — fields of Free Pascal objects through chains and temporaries in pseudo-C (#276)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! An expression whose class is known reads its fields by name: `arg_0` in a method, a field whose
//! type is a class (`arg_0->Market`), a field of a record a field holds (`arg_0->Content.Price`),
//! the result of `x as TClass` (`fpc_do_as`), and a temporary every assignment of which is such an
//! expression of one class. `*(f64 *)(arg_0->Market + 0x10)` becomes `arg_0->Market->Price`.

use std::collections::{BTreeMap, HashMap};

use super::rtti::Record;
use super::{Classes, Member};

/// The most records nested in one another that a name follows.
const MAX_NESTING: usize = 8;

/// The most rounds of naming and typing temporaries.
const ROUNDS: usize = 8;

/// The classes of expressions in one function.
struct Types<'a> {
    classes: &'a Classes,
    vars: HashMap<String, u64>,
    fields: HashMap<u64, BTreeMap<u64, Member<'a>>>,
}

impl<'a> Types<'a> {
    fn fields(&mut self, class: u64) -> &BTreeMap<u64, Member<'a>> {
        let classes = self.classes;
        self.fields.entry(class).or_insert_with(|| classes.fields(class))
    }

    /// The class of `chain` (`var`, `var->A->B`, `var->A.B` through a record field), when every
    /// link is known.
    fn class_of(&mut self, chain: &str) -> Option<u64> {
        let classes = self.classes;
        let word = |text: &str| text.bytes().take_while(|&b| is_word(b)).count();
        let (var, mut rest) = chain.split_at(word(chain));
        // A class, or a record a field holds.
        let mut at: (Option<u64>, Option<&Record>) = (Some(*self.vars.get(var)?), None);
        while !rest.is_empty() {
            let (arrow, after) = match rest.strip_prefix("->") {
                Some(after) => (true, after),
                None => (false, rest.strip_prefix('.')?),
            };
            let (name, next) = after.split_at(word(after));
            rest = next;
            at = match (at, arrow) {
                ((Some(class), _), true) => {
                    let member = self.fields(class).values().find(|member| member.name == name).copied()?;
                    (member.class, member.record)
                }
                ((_, Some(record)), false) => {
                    let field = record.fields.iter().find(|field| field.name == name)?;
                    (field.class, field.type_info.and_then(|type_info| classes.record(type_info)))
                }
                _ => return None,
            };
        }
        at.0
    }

    /// What `offset` in an object of `class` reads: a field, or a field of the record a field holds
    /// (`Content.Price`), as deep as the records go, and `f_<offset>` in the record past what its
    /// RTTI names.
    fn name_at(&mut self, class: u64, offset: u64) -> Option<String> {
        let classes = self.classes;
        let (&start, &member) = self.fields(class).range(..=offset).next_back()?;
        match member.record {
            Some(record) => Some(format!("{}.{}", member.name, record_path(classes, record, offset - start, 0)?)),
            None => (start == offset).then(|| member.name.to_owned()),
        }
    }
}

/// `text` with the fields of `arg_0`, an object of the class at `vmt` in a method, and of
/// everything reached from it or cast with `as`, named.
pub fn name_fields(text: &str, classes: &Classes, vmt: Option<u64>) -> String {
    let vars = vmt.map(|vmt| ("arg_0".to_owned(), vmt)).into_iter().collect();
    let mut types = Types { classes, vars, fields: HashMap::new() };
    let mut text = text.to_owned();
    for _ in 0..ROUNDS {
        // Each pass names the innermost field of a nested access: repeat until nothing changes.
        while let Some(next) = name_pass(&text, &mut types) {
            text = next;
        }
        let found = typed_vars(&text, &mut types);
        if found.iter().all(|(var, class)| types.vars.get(var) == Some(class)) {
            break;
        }
        types.vars.extend(found);
    }
    text
}

/// Every `*(T *)(BASE + OFF)` whose BASE has a class naming OFF, as `BASE->Name`; none when
/// nothing changes.
fn name_pass(text: &str, types: &mut Types<'_>) -> Option<String> {
    let mut out = String::with_capacity(text.len());
    let mut copied = 0;
    let mut changed = false;
    let mut from = 0;
    while let Some(found) = text[from..].find("*(") {
        let start = from + found;
        from = start + 2;
        let Some((base, offset, end)) = deref(&text[start..]) else { continue };
        let Some(class) = types.class_of(base) else { continue };
        let Some(name) = types.name_at(class, offset) else { continue };
        out.push_str(&text[copied..start]);
        out.push_str(base);
        out.push_str("->");
        out.push_str(&name);
        copied = start + end;
        from = copied;
        changed = true;
    }
    out.push_str(&text[copied..]);
    changed.then_some(out)
}

/// `*(T *)(BASE + OFF)` at the start of `text`: BASE, OFF and the length of the access.
fn deref(text: &str) -> Option<(&str, u64, usize)> {
    let rest = text.strip_prefix("*(")?;
    let ty = rest.find(" *)(")?;
    if ty == 0 || !rest[..ty].bytes().all(is_word) {
        return None;
    }
    let inner = &rest[ty + 4..];
    let base_len = chain_len(inner);
    let after = inner[base_len..].strip_prefix(" + ")?;
    let digits = after.find(')')?;
    let offset = super::c_names::parse_offset(&after[..digits])?;
    let end = 2 + ty + 4 + base_len + 3 + digits + 1;
    (base_len > 0).then(|| (&inner[..base_len], offset, end))
}

/// The length of a chain `name((->|.)name)*` at the start of `text`.
fn chain_len(text: &str) -> usize {
    let bytes = text.as_bytes();
    let word = |from: usize| bytes.get(from..).map_or(0, |rest| rest.iter().take_while(|&&b| is_word(b)).count());
    let mut at = word(0);
    while at > 0 {
        let link = if bytes.get(at..at + 2) == Some(b"->".as_slice()) {
            2
        } else if bytes.get(at) == Some(&b'.') {
            1
        } else {
            break;
        };
        let next = word(at + link);
        if next == 0 {
            break;
        }
        at += link + next;
    }
    at
}

/// The name of `offset` in `record`: its field there, through nested records; `f_<offset>` when no
/// field starts there; none past the record.
fn record_path(classes: &Classes, record: &Record, offset: u64, depth: usize) -> Option<String> {
    if offset >= record.size {
        return None;
    }
    let field = record.fields.iter().filter(|field| field.offset <= offset).max_by_key(|field| field.offset);
    if let Some(field) = field {
        let nested = field.type_info.and_then(|type_info| classes.record(type_info)).filter(|_| depth < MAX_NESTING);
        if let Some(path) = nested.and_then(|nested| record_path(classes, nested, offset - field.offset, depth + 1)) {
            return Some(format!("{}.{path}", field.name));
        }
        if field.offset == offset {
            return Some(field.name.clone());
        }
    }
    Some(format!("f_{offset:x}"))
}

/// `fpc_do_as(VMT, x)`, the code of `x as TClass`: an object of the class at VMT.
fn as_cast(value: &str, classes: &Classes) -> Option<u64> {
    let (callee, args) = value.strip_suffix(')')?.split_once('(')?;
    if !callee.trim_start_matches('$').eq_ignore_ascii_case("fpc_do_as") {
        return None;
    }
    let vmt = super::c_names::parse_offset(args.split(',').next()?.trim())?;
    classes.at(vmt).map(|class| class.vmt)
}

/// The temporaries every assignment of which is a chain of one class.
fn typed_vars(text: &str, types: &mut Types<'_>) -> HashMap<String, u64> {
    let mut seen: HashMap<String, Option<u64>> = HashMap::new();
    for line in text.lines() {
        let Some((lhs, rhs)) = line.trim().split_once(" = ") else { continue };
        // `T var = ...` or `var = ...`; a store (`*(T *)(p) = ...`, `a->b = ...`) is not one.
        let Some(var) = lhs
            .rsplit([' ', '*'])
            .next()
            .filter(|var| !var.is_empty() && var.bytes().all(is_word) && !lhs.contains(['(', '[', '-', '.']))
        else {
            continue;
        };
        if var == "arg_0" {
            continue;
        }
        let value = rhs.split(';').next().unwrap_or(rhs).trim();
        let class = if chain_len(value) == value.len() { types.class_of(value) } else { as_cast(value, types.classes) };
        let entry = seen.entry(var.to_owned()).or_insert(class);
        if *entry != class {
            *entry = None;
        }
    }
    seen.into_iter().filter_map(|(var, class)| Some((var, class?))).collect()
}

const fn is_word(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

#[cfg(test)]
mod tests {
    use super::{chain_len, deref};

    #[test]
    fn accesses_and_chains_are_read_whole() {
        assert_eq!(chain_len("arg_0->Market + 8"), 13);
        assert_eq!(chain_len("v_3)"), 3);
        assert_eq!(chain_len("->x"), 0);
        assert_eq!(deref("*(f64 *)(arg_0->Market + 0x10) * 2"), Some(("arg_0->Market", 0x10, 30)));
        assert_eq!(deref("*(u64 *)(*(u64 *)(arg_0 + 8) + 16)"), None);
        assert_eq!(deref("*(const u8 *)(arg_0 + 8)"), None);
    }
}
