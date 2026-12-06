/*
 * XRef — serde type shapes: the serializer of a struct variant, inside its enum's serializer
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A derived `Serialize` of an enum writes every variant in one function, one arm of a `match`
//! per variant: the variant's name, then the keys of its fields.
//!
//! ```text
//! lea r8, [setFee]; mov r9d, 6; call serialize_struct_variant
//! lea rsi, [fee];   mov edx, 3; call serialize_field
//! lea rsi, [note];  mov edx, 4; call serialize_field
//! ```
//!
//! One or two keys are too few to know a serializer by, as other types write such keys too.
//! Written by one arm of the match over the enum, and by no other arm, they are that variant's
//! own (see `arms`). Without a table to tell the arms apart, the keys written after the
//! variant's name and before the name of another variant are. The ways around each write are
//! then followed from the start of the arm, or from the write of the name.

use super::Catalog;
use crate::schema::index::Index;
use crate::schema::model::{Confidence, Evidence, Kind};
use crate::schema::serialize::{Emission, Sites, agrees, candidates, flow_of, skips, write_order};

mod arms;

/// Key writes of one variant: the function, where the variant's code starts (the arm, or the
/// write of the variant's name) and the key loads.
struct Run {
    function: u64,
    entry: u64,
    window: Sites,
}

/// The runs of `names` that follow a write of the name `variant` and come before the next write
/// of a name of the enum's variants (`all`).
fn after_name(index: &Index<'_>, names: &[String], variant: &str, all: &[String]) -> Vec<Run> {
    let marks = index.strings.key_loads(variant);
    let mut runs = Vec::new();
    for (function, sites) in candidates(index, names) {
        let names_of_variants: Vec<u64> = all
            .iter()
            .flat_map(|other| index.strings.key_loads(other))
            .filter(|load| load.function == function)
            .map(|load| load.ip)
            .collect();
        for mark in marks.iter().filter(|mark| mark.function == function) {
            let end = names_of_variants.iter().copied().filter(|ip| *ip > mark.ip).min().unwrap_or(u64::MAX);
            let window: Sites = sites.iter().copied().filter(|(ip, _)| *ip > mark.ip && *ip < end).collect();
            runs.push(Run { function, entry: mark.ip, window });
        }
    }
    runs
}

/// The serializer evidence from `runs`, when those that write each of `names` once in the order
/// `known` gives all write them in one order.
fn finish(index: &Index<'_>, names: &[String], known: &[Option<&str>], mut runs: Vec<Run>) -> Option<Emission> {
    let each_once = |window: &Sites| {
        window.len() == names.len() && (0..names.len()).all(|name| window.iter().any(|(_, found)| *found == name))
    };
    runs.retain(|run| each_once(&run.window) && agrees(&run.window, names, known));
    let span = |run: &Run| run.window.last().map_or(0, |last| last.0.abs_diff(run.entry));
    runs.sort_by_key(|run| (span(run), run.function, run.entry));
    let written = |run: &Run| run.window.iter().map(|(_, name)| *name).collect::<Vec<_>>();
    let first = runs.first()?;
    if runs.iter().any(|run| written(run) != written(first)) {
        return None;
    }
    let body = flow_of(index, first.function)?;
    let sites = write_order(&body, &first.window)?;
    let entry = body.at(first.entry)?;
    // The variant's code goes on to its first key, which it does not start with.
    if sites.first() == Some(&entry) || !body.flood_at(entry, &[])[*sites.first()?] {
        return None;
    }
    let (skipped, guessed) = skips(&body, Some(entry), &sites);
    Some(Emission {
        function: first.function,
        order: first.window.iter().map(|(_, name)| names[*name].clone()).collect(),
        skipped,
        sites: first.window.iter().map(|(ip, _)| *ip).collect(),
        guessed,
    })
}

impl Catalog<'_> {
    /// Read the serializer of each struct variant that has none from its enum's serializer.
    pub(super) fn write_variants(&mut self, index: &Index<'_>) {
        let mut found: Vec<(usize, Emission)> = Vec::new();
        for owner in self.types.iter().filter(|owner| owner.kind == Kind::Enum) {
            let all: Vec<String> = owner.variants.iter().filter_map(|variant| variant.name.clone()).collect();
            // The struct variants with every key known and nothing read of their serializer.
            let mut open: Vec<(usize, Option<usize>, &str, Vec<String>)> = Vec::new();
            for variant in &owner.variants {
                let (Some(name), Some(ident)) = (&variant.name, &variant.ident) else { continue };
                let own = self.named(&format!("{}::{ident}", owner.name));
                let Some(at) = own.into_iter().find(|at| self.types[*at].kind == Kind::StructVariant) else { continue };
                let target = &self.types[at];
                let keys: Vec<String> = target.fields.iter().filter_map(|field| field.name.clone()).collect();
                let unread = target.fields.iter().all(|field| field.skipped_on_serialize.is_none())
                    && !target.evidence.iter().any(|evidence| evidence.what == "serializer");
                if !keys.is_empty() && keys.len() == target.fields.len() && unread {
                    open.push((at, variant.index, name, keys));
                }
            }
            if open.is_empty() {
                continue;
            }
            let wanted: Vec<arms::Wanted<'_>> =
                open.iter().map(|(_, index, _, keys)| arms::Wanted { index: *index, keys }).collect();
            let by_arm = arms::arm_runs(index, owner.variants.len(), &all, &wanted);
            for ((at, _, name, keys), runs) in open.iter().zip(by_arm) {
                let known: Vec<Option<&str>> = keys.iter().map(|key| Some(key.as_str())).collect();
                let emission = finish(index, keys, &known, runs)
                    .or_else(|| finish(index, keys, &known, after_name(index, keys, name, &all)));
                found.extend(emission.map(|emission| (*at, emission)));
            }
        }
        for (at, emission) in found {
            let target = &mut self.types[at];
            for field in &mut target.fields {
                let place = field.name.as_ref().and_then(|name| emission.order.iter().position(|key| key == name));
                field.skipped_on_serialize = place.and_then(|place| emission.skipped[place]);
            }
            target.evidence.push(Evidence { what: "serializer", address: emission.function });
            if emission.guessed {
                target.doubt(
                    Confidence::Inferred,
                    "whether the last field is left out by the serializer was read from what its branch tests"
                        .to_owned(),
                );
            }
        }
    }
}
