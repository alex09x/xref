/*
 * XRef — fields of Free Pascal objects through chains and temporaries in pseudo-C (#276)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! An expression whose class is known reads its fields by name: `arg_0` in a method, a field whose
//! type is a class (`arg_0->Market`), and a temporary every assignment of which is such an
//! expression of one class. `*(f64 *)(arg_0->Market + 0x10)` becomes `arg_0->Market->Price`.

use std::collections::{BTreeMap, HashMap};

use super::{Classes, Member};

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

    /// The class of `chain` (`var`, `var->A->B`), when every link is known.
    fn class_of(&mut self, chain: &str) -> Option<u64> {
        let mut links = chain.split("->");
        let mut class = *self.vars.get(links.next()?)?;
        for name in links {
            class = self.fields(class).values().find(|member| member.name == name)?.class?;
        }
        Some(class)
    }
}

/// `text` with the fields of `arg_0`, an object of the class at `vmt`, and of everything reached
/// from it, named.
pub fn name_fields(text: &str, classes: &Classes, vmt: u64) -> String {
    let mut types = Types { classes, vars: HashMap::from([("arg_0".to_owned(), vmt)]), fields: HashMap::new() };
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
        let Some(member) = types.fields(class).get(&offset).copied() else { continue };
        out.push_str(&text[copied..start]);
        out.push_str(base);
        out.push_str("->");
        out.push_str(member.name);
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

/// The length of a chain `name(->name)*` at the start of `text`.
fn chain_len(text: &str) -> usize {
    let bytes = text.as_bytes();
    let word = |from: usize| bytes.get(from..).map_or(0, |rest| rest.iter().take_while(|&&b| is_word(b)).count());
    let mut at = word(0);
    while at > 0 && bytes.get(at..at + 2) == Some(b"->".as_slice()) {
        let next = word(at + 2);
        if next == 0 {
            break;
        }
        at += 2 + next;
    }
    at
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
        let class = (chain_len(value) == value.len()).then(|| types.class_of(value)).flatten();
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
