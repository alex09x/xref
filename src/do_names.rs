/*
 * XRef — names that the condition of a `do` loop reads
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! The condition of a `do` loop stands outside of its body, where C does not know the names of the body.
//! One that the condition reads is declared in front of the loop (#545). The operands of a comparison that several blocks
//! read can be declared in one of them, and then all of the function knows them (#619).

use std::collections::{BTreeMap, HashSet};

use crate::goto_elim::leading_pad;
use crate::idents::has_ident;

const TYPES: [&str; 13] =
    ["u8", "u16", "u32", "u64", "u128", "i32", "i64", "i128", "f32", "f64", "usize", "unk32", "unk64"];

/// The type and the name that `line` declares together with a value: `u64 lhs_40 = v_2;`.
fn declared(line: &str) -> Option<(&str, &str)> {
    let (left, _) = line.trim_start().split_once(" = ")?;
    let (ty, name) = left.rsplit_once(' ')?;
    TYPES.contains(&ty).then_some((ty, name))
}

/// `line` without the type of the declaration that it is.
fn without_type(line: &mut String, ty: usize) {
    let start = leading_pad(line).len();
    line.replace_range(start..=start + ty, "");
}

/// A block that stands in the listing twice declares its names once.
fn declare_once(lines: &mut [String]) {
    let (mut scopes, mut opened) = (vec![0], 0);
    let mut names: HashSet<(usize, String)> = HashSet::new();
    for line in lines {
        let text = line.trim();
        if text.starts_with('}') && scopes.len() > 1 {
            scopes.pop();
        }
        if crate::text_lines::opens_block(text) {
            opened += 1;
            scopes.push(opened);
        }
        let scope = scopes.last().copied().unwrap_or(0);
        let Some((ty, name)) = declared(line).map(|(ty, name)| (ty.len(), name.to_owned())) else { continue };
        if !names.insert((scope, name)) {
            without_type(line, ty);
        }
    }
}

/// Moves the declarations out of the bodies of the `do` loops in `lines`.
pub fn hoist(lines: &mut Vec<String>) {
    declare_once(lines);
    let mut end = 0;
    while end < lines.len() {
        let pad = leading_pad(&lines[end]).to_owned();
        let Some(condition) = lines[end].trim_start().strip_prefix("} while (").map(str::to_owned) else {
            end += 1;
            continue;
        };
        let head = (0..end).rev().find(|&at| leading_pad(&lines[at]) == pad && lines[at].trim() == "do {");
        let Some(head) = head else {
            end += 1;
            continue;
        };
        let mut names = Vec::new();
        for line in &mut lines[head + 1..end] {
            let Some((ty, name)) = declared(line).filter(|(_, name)| has_ident(&condition, name)) else { continue };
            names.push(format!("{pad}{ty} {name};"));
            let ty = ty.len();
            without_type(line, ty);
        }
        names.sort_unstable();
        names.dedup();
        end += names.len() + 1;
        lines.splice(head..head, names);
    }
    declare_for_all(lines);
}

/// The names in `line` that the code gives to what a comparison or an instruction has read.
fn kept_names(line: &str) -> impl Iterator<Item = &str> {
    let words = line.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'));
    words.filter(|word| ["lhs_", "rhs_", "cond_", "old_", "ret_"].iter().any(|kept| word.starts_with(kept)))
}

/// The type and the name that `line` declares, with a value or without one.
fn declares(line: &str) -> Option<(&str, &str)> {
    declared(line).or_else(|| {
        let (ty, name) = line.trim().strip_suffix(';')?.split_once(' ')?;
        (TYPES.contains(&ty) && kept_names(name).next() == Some(name)).then_some((ty, name))
    })
}

/// The lines with the blocks that each one stands in.
fn with_scopes(lines: &[String]) -> impl Iterator<Item = (&String, Vec<usize>)> {
    let (mut scopes, mut opened) = (vec![0], 0);
    lines.iter().map(move |line| {
        let text = line.trim();
        if text.starts_with('}') && scopes.len() > 1 {
            scopes.pop();
        }
        let own = scopes.clone();
        if crate::text_lines::opens_block(text) {
            opened += 1;
            scopes.push(opened);
        }
        (line, own)
    })
}

/// Declares the names in front of `lines` that a block declares and code outside of it reads.
fn declare_for_all(lines: &mut Vec<String>) {
    // Each name with its type, and where it is declared: the line and its block.
    let mut known: BTreeMap<String, (String, Vec<(usize, usize)>)> = BTreeMap::new();
    for (at, (line, scopes)) in with_scopes(lines).enumerate() {
        if let Some((ty, name)) = declares(line).filter(|(_, name)| kept_names(name).next().is_some()) {
            let (_, found) = known.entry(name.to_owned()).or_insert_with(|| (ty.to_owned(), Vec::new()));
            found.push((at, scopes.last().copied().unwrap_or(0)));
        }
    }
    if known.is_empty() {
        return;
    }
    let mut outside: HashSet<String> = HashSet::new();
    for (at, (line, scopes)) in with_scopes(lines).enumerate() {
        for name in kept_names(line) {
            let places = known.get(name).map_or(&[][..], |(_, places)| places);
            let reaches = |&(from, scope): &(usize, usize)| from <= at && scopes.contains(&scope);
            if !places.is_empty() && !places.iter().any(reaches) {
                outside.insert(name.to_owned());
            }
        }
    }
    if outside.is_empty() {
        return;
    }
    let is_outside = |line: &str| declares(line).is_some_and(|(_, name)| outside.contains(name));
    lines.retain(|line| declared(line).is_some() || !is_outside(line));
    for line in lines.iter_mut().filter(|line| is_outside(line)) {
        if let Some(ty) = declared(line).map(|(ty, _)| ty.len()) {
            without_type(line, ty);
        }
    }
    let pad = lines.first().map(|line| leading_pad(line).to_owned()).unwrap_or_default();
    let first = known.into_iter().filter(|(name, _)| outside.contains(name));
    let first: Vec<String> = first.map(|(name, (ty, _))| format!("{pad}{ty} {name};")).collect();
    lines.splice(0..0, first);
}

#[cfg(test)]
mod tests {
    use super::hoist;

    #[test]
    fn a_block_that_stands_twice_declares_its_names_once() {
        let mut lines =
            ["  if (a) {", "    u64 old_8 = v_1;", "  }", "  u64 old_8 = v_1;", "L_9:", "  u64 old_8 = v_1;"]
                .map(str::to_owned)
                .to_vec();
        hoist(&mut lines);
        assert_eq!(lines[1], "    u64 old_8 = v_1;");
        assert_eq!(lines[3..], ["  u64 old_8 = v_1;", "L_9:", "  old_8 = v_1;"]);
    }

    #[test]
    fn a_name_that_code_outside_of_its_block_reads_is_declared_for_all_of_it() {
        let mut lines = [
            "  if (a) {",
            "    u32 lhs_8 = v_1;",
            "    u32 rhs_8 = v_2;",
            "    skip_10 = lhs_8 < rhs_8;",
            "  } else {",
            "    u32 rhs_8 = v_3;",
            "    v_1 = rhs_8;",
            "  }",
            "  if (lhs_8 != 2) {",
            "    return lhs_8;",
        ]
        .map(str::to_owned)
        .to_vec();
        hoist(&mut lines);
        assert_eq!(lines[..3], ["  u32 lhs_8;", "  if (a) {", "    lhs_8 = v_1;"]);
        assert_eq!(lines[3], "    u32 rhs_8 = v_2;");
        assert_eq!(lines.last().map(String::as_str), Some("    return lhs_8;"));
    }

    #[test]
    fn a_name_of_a_loop_is_known_behind_the_block_of_the_loop_and_in_front_of_it() {
        let lines = [
            "L_4:",
            "  v_1 = lhs_20;",
            "  if (a) {",
            "    do {",
            "      u64 lhs_20 = v_2;",
            "    } while (lhs_20 != 0);",
            "  }",
        ];
        let mut lines = lines.map(str::to_owned).to_vec();
        hoist(&mut lines);
        assert_eq!(lines[0].trim(), "u64 lhs_20;");
        assert_eq!(lines[3..6], ["  if (a) {", "    do {", "      lhs_20 = v_2;"]);
    }

    #[test]
    fn a_name_that_the_condition_reads_is_declared_in_front_of_the_loop() {
        let mut lines: Vec<String> = [
            "if (a) {",
            "  do {",
            "    do {",
            "      u32 rhs_10 = v_1;",
            "    } while (v_1 != rhs_10);",
            "    u64 lhs_20 = v_2;",
            "    u64 lhs_28 = v_2;",
            "    v_2 = v_3;",
            "    if ((u8)lhs_28 == 0) break;",
            "  } while ((u8)lhs_20 != 0);",
            "}",
        ]
        .into_iter()
        .map(str::to_owned)
        .collect();
        hoist(&mut lines);
        assert_eq!(
            lines,
            [
                "if (a) {",
                "  u64 lhs_20;",
                "  do {",
                "    u32 rhs_10;",
                "    do {",
                "      rhs_10 = v_1;",
                "    } while (v_1 != rhs_10);",
                "    lhs_20 = v_2;",
                "    u64 lhs_28 = v_2;",
                "    v_2 = v_3;",
                "    if ((u8)lhs_28 == 0) break;",
                "  } while ((u8)lhs_20 != 0);",
                "}",
            ]
        );
    }
}
