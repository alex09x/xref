/*
 * XRef — serde type shapes: the keys each arm of an enum's serializer writes
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! The serializer of an enum dispatches on the variant through a jump table with one arm per
//! variant. What an arm reaches and no other arm does is that variant's code: the keys it loads
//! there are its fields'. Every arm also loads names that frame the variant (the enum's Rust
//! name, the variant's own name, often through a table), so a name most arms load, and a name
//! of a variant, is no key. The arm whose other names are exactly a variant's keys writes them.

use std::collections::{HashMap, HashSet};

use super::Run;
use crate::schema::code::Body;
use crate::schema::index::Index;
use crate::schema::serialize::{Sites, candidates};
use crate::tables::{Table, tables};

/// A struct variant whose serializer is looked for: its index and the names of its fields.
pub struct Wanted<'w> {
    pub index: Option<usize>,
    pub keys: &'w [String],
}

/// For each arm of `table`, the names of `loads` it loads and no other arm does.
fn own<'t>(body: &Body, table: &Table, loads: &[(u64, &'t str)]) -> Vec<Vec<(u64, &'t str)>> {
    let jump = body.jump_through(table);
    let nested: HashMap<usize, Vec<usize>> =
        body.jumps.iter().filter(|(at, _)| Some(**at) != jump).map(|(at, arms)| (*at, arms.clone())).collect();
    let reach: Vec<Vec<bool>> = table
        .arms
        .iter()
        .map(|arm| body.at(*arm).map_or_else(Vec::new, |start| body.flood_with(start, &nested)))
        .collect();
    let mut arms_reaching = vec![0_u32; body.listing.len()];
    for reached in &reach {
        for (count, hit) in arms_reaching.iter_mut().zip(reached) {
            *count += u32::from(*hit);
        }
    }
    let alone = |reached: &Vec<bool>, ip: u64| {
        body.at(ip).is_some_and(|at| reached.get(at) == Some(&true) && arms_reaching[at] == 1)
    };
    reach.iter().map(|reached| loads.iter().filter(|(ip, _)| alone(reached, *ip)).copied().collect()).collect()
}

/// The functions that load every key of at least two of `wanted` (of the only one, when one is
/// wanted): where the enum's serializer may be.
fn writers(index: &Index<'_>, wanted: &[Wanted<'_>]) -> HashSet<u64> {
    let mut covering: HashMap<u64, usize> = HashMap::new();
    for want in wanted {
        for function in candidates(index, want.keys).into_keys() {
            *covering.entry(function).or_default() += 1;
        }
    }
    let least = wanted.len().min(2);
    covering.into_iter().filter(|(_, count)| *count >= least).map(|(function, _)| function).collect()
}

/// For each of `wanted`, the struct variants of one enum of `variants` variants named `all`: the
/// key loads of the one arm of a match over the enum that loads its keys and no other names.
pub fn arm_runs(index: &Index<'_>, variants: usize, all: &[String], wanted: &[Wanted<'_>]) -> Vec<Vec<Run>> {
    let mut runs: Vec<Vec<Run>> = wanted.iter().map(|_| Vec::new()).collect();
    let functions = writers(index, wanted);
    let loads = index.strings.loads_in(&functions);
    let fits = |table: &&Table| table.arms.len() == variants || table.arms.len() == variants + 1;
    for function in &functions {
        let Some(range) = index.image.function_at(*function) else { continue };
        let found = tables(index.image, &range);
        if !found.iter().any(|table| fits(&table)) {
            continue;
        }
        let body = Body::new(index.image, &range).with_tables(&found).with_dead_ends(index.image);
        let in_function = loads.get(function).map_or(&[][..], Vec::as_slice);
        for table in found.iter().filter(fits) {
            let by_arm = own(&body, table, in_function);
            let mut arms_loading: HashMap<&str, usize> = HashMap::new();
            for arm in &by_arm {
                let mut texts: Vec<&str> = arm.iter().map(|(_, text)| *text).collect();
                texts.sort_unstable();
                texts.dedup();
                for text in texts {
                    *arms_loading.entry(text).or_default() += 1;
                }
            }
            let framing = |text: &str| {
                arms_loading.get(text).is_some_and(|count| count * 2 > by_arm.len())
                    || all.iter().any(|name| name == text)
            };
            let keys_of = |arm: usize| {
                let mut texts: Vec<&str> =
                    by_arm[arm].iter().map(|(_, text)| *text).filter(|text| !framing(text)).collect();
                texts.sort_unstable();
                texts
            };
            for (want, into) in wanted.iter().zip(&mut runs) {
                let mut keys: Vec<&str> = want.keys.iter().map(String::as_str).collect();
                keys.sort_unstable();
                let matching: Vec<usize> =
                    (0..by_arm.len().min(variants)).filter(|arm| keys_of(*arm) == keys).collect();
                let arm = match matching.as_slice() {
                    [one] => *one,
                    many => match want.index.filter(|index| many.contains(index)) {
                        Some(index) => index,
                        None => continue,
                    },
                };
                let window: Sites = by_arm[arm]
                    .iter()
                    .filter_map(|(ip, text)| Some((*ip, want.keys.iter().position(|key| key == text)?)))
                    .collect();
                into.push(Run { function: *function, entry: table.arms[arm], window });
            }
        }
    }
    runs
}
