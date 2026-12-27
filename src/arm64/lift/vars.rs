/*
 * XRef — AArch64 pseudo-C: registers and stack slots as declared variables (#373)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! The lifter names values by the register holding them (`x8`, `v0`) and stack slots by their
//! offset (`local_3c8`). This pass renames them the way the x86-64 pseudo-C does: a parameter
//! register is `arg_N`, any other register a `v_N` (or `ptr_N` when it is used as an address),
//! a stack slot `slot_N`, each declared at the top of the function with the type its uses give.
//! A slot holding a pointer to its own inline buffer (the small-string layout: pointer, length,
//! 16 bytes) is a structure: `slot_3c8.ptr = &slot_3c8.buf;`.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use super::access::Regs;
use super::types::Facts;

/// A stack slot the lifter names: `local_N` below the entry stack pointer, `stack_N` above it.
fn slot_offset(token: &str) -> Option<i64> {
    if let Some(hex) = token.strip_prefix("local_") {
        return i64::from_str_radix(hex, 16).ok().map(|n| -n);
    }
    i64::from_str_radix(token.strip_prefix("stack_")?, 16).ok()
}

/// What a second variable of a register counts from.
const SECOND: usize = 64;
/// What a parameter in floating point counts from that its register is not one variable with.
const PASSED: usize = 128;
/// What a vector counts from: its register can have numbers, too.
const VECTOR: usize = 192;

/// The register a lifter name stands for: `x8` is 8, `v1` is 33, `q1` the vector in it, and `w8` a second
/// variable of `x8`.
fn register(token: &str) -> Option<usize> {
    let (base, digits) = match token.as_bytes().first()? {
        b'x' => (0, &token[1..]),
        b'v' => (32, &token[1..]),
        b'w' => (SECOND, &token[1..]),
        b'd' => (PASSED, &token[1..]),
        b'q' => (VECTOR, &token[1..]),
        _ => return None,
    };
    if digits.is_empty() || digits.len() > 2 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let n: usize = digits.parse().ok()?;
    (n < if matches!(base, 32 | PASSED | VECTOR) { 32 } else { 31 }).then_some(base + n)
}

/// `line` with every identifier outside strings and comments replaced as `rename` says; it is
/// given the identifier and whether `&` takes its address.
fn map_identifiers(line: &str, rename: &mut dyn FnMut(&str, bool) -> Option<String>) -> String {
    let bytes = line.as_bytes();
    let mut out = String::with_capacity(line.len());
    let mut at = 0;
    while at < bytes.len() {
        let c = bytes[at];
        let start = at;
        if c == b'"' {
            at += 1;
            while at < bytes.len() && bytes[at] != b'"' {
                at += if bytes[at] == b'\\' { 2 } else { 1 };
            }
            at = (at + 1).min(bytes.len());
            out.push_str(&line[start..at]);
        } else if line[at..].starts_with("/*") {
            at = line[at..].find("*/").map_or(bytes.len(), |end| at + end + 2);
            out.push_str(&line[start..at]);
        } else if c.is_ascii_alphabetic() || c == b'_' {
            while at < bytes.len() && (bytes[at].is_ascii_alphanumeric() || bytes[at] == b'_') {
                at += 1;
            }
            let word = &line[start..at];
            let address = out.ends_with('&');
            out.push_str(&rename(word, address).unwrap_or_else(|| word.to_owned()));
        } else if c.is_ascii_digit() {
            while at < bytes.len() && (bytes[at].is_ascii_alphanumeric() || bytes[at] == b'.') {
                at += 1;
            }
            out.push_str(&line[start..at]);
        } else {
            let next = line[at..].chars().next().map_or(1, char::len_utf8);
            at += next;
            out.push_str(&line[start..at]);
        }
    }
    out
}

/// The slots holding a pointer to their own buffer 16 bytes on: `local_A = &local_B;` with `B`
/// 16 bytes above `A`, or `local_A = (&local_A + 0x10);`.
fn small_strings(lines: &[String]) -> BTreeSet<i64> {
    let mut found = BTreeSet::new();
    for line in lines {
        let Some((left, right)) = line.trim().strip_suffix(';').and_then(|s| s.split_once(" = ")) else { continue };
        let Some(at) = slot_offset(left).filter(|at| *at < 0) else { continue };
        let right = right.trim_start_matches('(').trim_end_matches(')');
        let target = right.strip_prefix('&').and_then(|rest| match rest.split_once(" + ") {
            Some((name, "0x10")) => slot_offset(name).filter(|&base| base == at).map(|base| base + 16),
            Some(_) => None,
            None => slot_offset(rest),
        });
        if target == Some(at + 16) {
            found.insert(at);
        }
    }
    found
}

/// `slot_3c8` for the slot at -0x3c8, `slot_in_10` for one the caller passed at +0x10.
fn slot_name(at: i64) -> String {
    if at < 0 { format!("slot_{:x}", at.unsigned_abs()) } else { format!("slot_in_{at:x}") }
}

/// The renamed body and the declarations it needs.
pub struct Renamed {
    pub declarations: Vec<String>,
    pub body: Vec<String>,
}

/// Rename the registers and slots of `lines`; `params` names the parameter registers, and those `apart` have a
/// variable of their own next to the parameter.
pub fn rename(lines: &[String], facts: &Facts, params: &BTreeMap<usize, String>, apart: Regs) -> Renamed {
    let strings = small_strings(lines);
    // The string a slot is part of, and which part.
    let part = |at: i64| -> Option<(i64, &'static str)> {
        [(0, "ptr"), (8, "len"), (16, "buf")]
            .into_iter()
            .find_map(|(delta, field)| strings.contains(&(at - delta)).then_some((at - delta, field)))
    };
    let mut vars: HashMap<usize, String> = HashMap::new();
    let mut order: Vec<usize> = Vec::new();
    let mut slots: BTreeSet<i64> = BTreeSet::new();
    let mut body = Vec::with_capacity(lines.len());
    for line in lines {
        let renamed = map_identifiers(line, &mut |word, address| {
            if let Some(at) = slot_offset(word) {
                return Some(match part(at) {
                    Some((base, "ptr")) if address => slot_name(base),
                    Some((base, field)) => {
                        slots.insert(base);
                        format!("{}.{field}", slot_name(base))
                    }
                    None => {
                        slots.insert(at);
                        slot_name(at)
                    }
                });
            }
            let register = register(word)?;
            let passed = if (PASSED..VECTOR).contains(&register) { register - PASSED + 32 } else { register };
            let own = register < SECOND && apart & (1 << register) != 0;
            if let Some(name) = params.get(&passed).filter(|_| !own) {
                return Some(name.clone());
            }
            let count = vars.len() + 1;
            let name = vars.entry(register).or_insert_with(|| {
                order.push(register);
                let stem = if register < PASSED && facts.pointer(register % SECOND) { "ptr" } else { "v" };
                format!("{stem}_{count}")
            });
            Some(name.clone())
        });
        // The address 16 bytes into a string slot is its buffer's.
        let renamed = strings.iter().fold(renamed, |text, &at| {
            let name = slot_name(at);
            text.replace(&format!("(&{name} + 0x10)"), &format!("&{name}.buf"))
                .replace(&format!("&{name} + 0x10"), &format!("&{name}.buf"))
        });
        // A parameter that goes into its own register.
        let same = renamed.trim().strip_suffix(';').and_then(|text| text.split_once(" = "));
        if same.is_none_or(|(name, value)| name != value || !name.starts_with("arg_")) {
            body.push(renamed);
        }
    }
    let mut declarations = Vec::new();
    for register in order {
        let ty = if register >= VECTOR { "u128" } else { facts.ty(register % SECOND) };
        let name = &vars[&register];
        declarations.push(if ty.ends_with('*') { format!("  {ty}{name};") } else { format!("  {ty} {name};") });
    }
    for at in slots {
        let name = slot_name(at);
        if strings.contains(&at) {
            declarations.push(format!("  struct {{ const void *ptr; u64 len; u8 buf[16]; }} {name};"));
        } else {
            declarations.push(format!("  {} {name};", facts.slot_type(at)));
        }
    }
    Renamed { declarations, body }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::super::types::Facts;
    use super::{map_identifiers, register, rename, small_strings};

    #[test]
    fn registers_become_declared_variables_and_slots_typed_locals() {
        let lines: Vec<String> = [
            "  local_3c8 = &local_3b8;",
            "  local_3c0 = 0;",
            "  x19 = fn_10(arg_0, &local_3c8);",
            "  if (x19 == v0) {",
            "    local_10 = x19 + x1;",
        ]
        .iter()
        .map(|line| (*line).to_owned())
        .collect();
        let params = BTreeMap::from([(0, "arg_0".to_owned()), (32, "arg_1".to_owned())]);
        let renamed = rename(&lines, &Facts::empty(), &params, 0);
        assert_eq!(
            renamed.body,
            [
                "  slot_3c8.ptr = &slot_3c8.buf;",
                "  slot_3c8.len = 0;",
                "  v_1 = fn_10(arg_0, &slot_3c8);",
                "  if (v_1 == arg_1) {",
                "    slot_10 = v_1 + v_2;",
            ]
        );
        assert_eq!(
            renamed.declarations,
            [
                "  u64 v_1;",
                "  u64 v_2;",
                "  struct { const void *ptr; u64 len; u8 buf[16]; } slot_3c8;",
                "  u64 slot_10;",
            ]
        );
    }

    #[test]
    fn registers_are_whole_identifiers_outside_strings_and_numbers() {
        assert_eq!(register("x8"), Some(8));
        assert_eq!(register("v1"), Some(33));
        assert_eq!(register("x31"), None);
        assert_eq!(register("v_1"), None);
        let line = "  x8 = fn_x1(\"x9 text\", 0x10) + x10; /* ldr x8 */";
        let mapped = map_identifiers(line, &mut |word, _| register(word).map(|n| format!("r{n}")));
        assert_eq!(mapped, "  r8 = fn_x1(\"x9 text\", 0x10) + r10; /* ldr x8 */");
    }

    #[test]
    fn a_slot_pointing_at_its_own_buffer_is_a_small_string() {
        let lines = ["  local_3c8 = &local_3b8;".to_owned(), "  local_40 = (&local_40 + 0x10);".to_owned()];
        assert_eq!(small_strings(&lines).into_iter().collect::<Vec<_>>(), [-0x3c8, -0x40]);
    }
}
