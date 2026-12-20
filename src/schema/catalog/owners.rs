/*
 * XRef — serde type shapes: the named enum an unnamed list of variant names belongs to, told by the arms that read its variants
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! An enum whose variants are renamed to short keys (`#[serde(rename = "l")]`) has a list of
//! names that look like none of its Rust identifiers, so the list stays unnamed. Its match can sit
//! above the enum's own functions, in the format's code that reads the key, where looking from the
//! enum does not reach it. Looked at from the list, the match is there: an arm that builds a struct
//! or tuple variant calls that variant's visitor, whose text names the enum. When the arms read the
//! variants of one named enum that has no list, one arm per variant, the list is that enum's, and
//! each of those arms tells which key is which variant.

use std::collections::{BTreeMap, BTreeSet};

use super::Catalog;
use super::payloads::{Match, Memo, listed, unnamed};
use crate::schema::model::{Kind, Tagging};

impl Catalog<'_> {
    /// An enum that may own a list it was not given: named, not untagged, without a list.
    fn without_list(&self, at: usize) -> bool {
        let found = &self.types[at];
        found.kind == Kind::Enum
            && !unnamed(found)
            && listed(found) == 0
            && found.tagging != Some(Tagging::Untagged)
            && found.variants.len() >= 2
    }

    /// The named enum without a list whose variants the arms of `found` read: the only such enum
    /// read by as many arms as it has variants with a visitor. `reads` names a variant of another
    /// enum by that enum (see `arm_reads`).
    fn reading_owner(&self, found: &Match, given: &BTreeSet<usize>) -> Option<usize> {
        let mut arms: BTreeMap<usize, usize> = BTreeMap::new();
        for read in &found.reads {
            let owners: BTreeSet<usize> = read
                .iter()
                .flat_map(|name| self.named(name))
                .filter(|at| !given.contains(at) && self.without_list(*at))
                .collect();
            for owner in owners {
                *arms.entry(owner).or_default() += 1;
            }
        }
        // A variant may carry another enum without a list: that enum is read by an arm or two.
        let mut owners = arms.into_iter().filter(|(owner, count)| *count == self.types[*owner].variants.len());
        let (Some((owner, _)), None) = (owners.next(), owners.next()) else { return None };
        Some(owner)
    }

    /// What each arm of `found` reads, seen from `owner`: what the arms agreed on, with the
    /// owner's own variant in place of the owner in each arm that reads it.
    fn owner_reads(&self, owner: usize, found: &Match, memo: &mut Memo) -> Vec<BTreeSet<String>> {
        let name = self.types[owner].name.clone();
        let prefix = format!("{name}::");
        let variants = self.arm_reads(owner, &found.own, memo);
        found
            .reads
            .iter()
            .zip(variants)
            .map(|(read, seen)| {
                let mut kept: BTreeSet<String> = read.iter().filter(|other| **other != name).cloned().collect();
                if read.contains(&name) {
                    kept.extend(seen.into_iter().filter(|other| other.starts_with(&prefix)));
                }
                kept
            })
            .collect()
    }

    /// Give each named enum without a list the unnamed list whose arms read its variants, and
    /// add the match, read again for that enum, to `matches`. `renamed` and `taken` record the
    /// lists given, as for the lists `link_variants` gives by length.
    pub(super) fn give_read_lists(
        &mut self,
        matches: &mut Vec<(usize, Match)>,
        renamed: &mut BTreeMap<String, String>,
        taken: &mut BTreeSet<usize>,
        memo: &mut Memo,
    ) {
        let mut given: BTreeSet<usize> =
            renamed.values().filter_map(|name| self.named(name).first().copied()).collect();
        let mut adopted: Vec<(usize, Match)> = Vec::new();
        for (list, found) in matches.iter() {
            if !unnamed(&self.types[*list]) || taken.contains(list) {
                continue;
            }
            let Some(owner) = self.reading_owner(found, &given) else { continue };
            let reads = self.owner_reads(owner, found, memo);
            let why = self.owned_why(owner, *list);
            renamed.insert(self.types[*list].name.clone(), self.types[owner].name.clone());
            self.adopt(owner, *list, why);
            given.insert(owner);
            taken.insert(*list);
            let (calls, own) = (found.calls.clone(), found.own.clone());
            adopted.push((owner, Match { table: found.table, reads, calls, own }));
        }
        matches.extend(adopted);
    }

    /// Why the list `list` went to `owner`, for the enum's notes.
    fn owned_why(&self, owner: usize, list: usize) -> String {
        format!(
            "its list of variant names is the one whose match calls its variants' visitors: {} of the list's {} arms each read one of them",
            self.types[owner].variants.len(),
            self.types[list].variants.len()
        )
    }
}
