/*
 * XRef — serde type shapes: what each variant of an enum carries, from the match in its deserializer
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use super::expects::Memo as Reached;
use super::{Catalog, readers};
use crate::graph::CallGraph;
use crate::schema::dispatch::{callers_within, dispatches};
use crate::schema::enums::NO_LIST;
use crate::schema::expect::normalized;
use crate::schema::model::{Confidence, Evidence, Kind, Payload, Tagging, Type, Variant};

/// Functions looked at behind one call of an arm.
const ARM_BUDGET: usize = 256;
/// The fewest arms a match must have to say which list of names an enum owns.
const MIN_COUNTED: usize = 4;
/// Calls between an enum's deserializer and the function that reads its variant's name.
const LIST_DEPTH: usize = 4;
/// Calls between the function holding an enum's match and the reader of its variant's name.
const MATCH_DEPTH: usize = 3;
/// Two tables of one size are copies of one match while fewer than one arm in `APART` of those
/// both read differs.
const APART: usize = 4;

/// Indices of the types read behind a call, by the call's target.
pub(super) type Memo = HashMap<u64, BTreeSet<usize>>;

/// A jump table that may be the match over an enum's variants: for each arm, the names of the
/// types the arm goes on to read.
pub(super) struct Match {
    pub(super) table: u64,
    pub(super) reads: Vec<BTreeSet<String>>,
    /// Every function each arm reaches a call of, also through code it shares with other arms.
    pub(super) calls: Vec<Vec<u64>>,
    /// The functions each arm calls and no other arm does: what `reads` was read from.
    pub(super) own: Vec<Vec<u64>>,
}

pub(super) fn unnamed(found: &Type) -> bool {
    found.kind == Kind::Enum && found.name.starts_with('{')
}

pub(super) fn listed(found: &Type) -> usize {
    found.variants.iter().filter(|variant| variant.index.is_some()).count()
}

/// The match over `size` variants among `tables`: the tables with that many arms, and those
/// with one more arm that reads nothing (the arm of a failed read of the variant's name).
///
/// Several such tables are copies of one deserializer when nearly every arm of both reads a
/// type in common: an arm then carries what all the copies read there, and nothing where two
/// of them read different types. Tables that differ in more arms are the matches of two enums
/// of one size, and none of them is taken.
fn agreed(tables: &[Match], size: usize) -> Option<Match> {
    let copies: Vec<Match> = tables
        .iter()
        .filter_map(|found| {
            let spare = found.reads.len() == size + 1 && found.reads[size].is_empty();
            let fits = found.reads.len() == size || spare;
            fits.then(|| Match {
                table: found.table,
                reads: found.reads[..size].to_vec(),
                calls: found.calls[..size.min(found.calls.len())].to_vec(),
                own: found.own[..size.min(found.own.len())].to_vec(),
            })
        })
        .collect();
    // Every two copies are compared as they were found, so the order they come in decides
    // nothing.
    let mut unclear: BTreeSet<usize> = BTreeSet::new();
    let reads = |copy: &Match| copy.reads.iter().any(|read| !read.is_empty());
    for (at, one) in copies.iter().enumerate() {
        for other in &copies[at + 1..] {
            let both = (0..size).filter(|arm| !one.reads[*arm].is_empty() && !other.reads[*arm].is_empty());
            let (apart, together): (Vec<usize>, Vec<usize>) =
                both.partition(|arm| one.reads[*arm].is_disjoint(&other.reads[*arm]));
            // Two tables that read types and none at the same arm show nothing in common.
            let strangers = together.is_empty() && reads(one) && reads(other);
            if strangers || apart.len() * APART > apart.len() + together.len() {
                return None;
            }
            unclear.extend(apart);
        }
    }
    let mut copies = copies.into_iter();
    let mut best = copies.next()?;
    for copy in copies {
        for (into, calls) in best.calls.iter_mut().zip(copy.calls) {
            if into.is_empty() {
                *into = calls;
            }
        }
        // Each copy may name the arm's variant: every copy's own calls are kept.
        for (into, own) in best.own.iter_mut().zip(copy.own) {
            into.extend(own);
            into.sort_unstable();
            into.dedup();
        }
        for (into, read) in best.reads.iter_mut().zip(copy.reads) {
            if into.is_empty() {
                *into = read;
            } else if !read.is_empty() {
                into.retain(|name| read.contains(name));
            }
        }
    }
    for arm in unclear {
        best.reads[arm].clear();
    }
    Some(best)
}

/// The sizes an enum without a list of names may have, largest first: the lengths of the tables
/// most of whose arms read a type, each also without a last arm that reads nothing.
fn sizes(tables: &[Match]) -> Vec<usize> {
    let mut sizes: BTreeSet<usize> = BTreeSet::new();
    for found in tables {
        let count = found.reads.len();
        let reading = found.reads.iter().filter(|read| !read.is_empty()).count();
        if count >= MIN_COUNTED && reading * 2 >= count {
            sizes.insert(count);
            if found.reads.last().is_some_and(BTreeSet::is_empty) {
                sizes.insert(count - 1);
            }
        }
    }
    sizes.into_iter().rev().collect()
}

impl Catalog<'_> {
    /// Starts of the functions that read the enum at `at` or one of its variants.
    fn deserializers(&self, at: usize) -> BTreeSet<u64> {
        let prefix = format!("{}::", self.types[at].name);
        let from = self.types.partition_point(|found| found.name.as_str() < prefix.as_str());
        let variants = (from..self.types.len()).take_while(|other| self.types[*other].name.starts_with(&prefix));
        variants.chain([at]).flat_map(|of| self.functions[of].iter().copied()).collect()
    }

    /// What each arm goes on to read, from the functions it calls alone (`calls`, by index), by
    /// type name, without the enum at `at`. A variant of another enum stands for that enum.
    pub(super) fn arm_reads(&self, at: usize, calls: &[Vec<u64>], memo: &mut Memo) -> Vec<BTreeSet<String>> {
        let own = self.types[at].name.as_str();
        let shown = |other: &usize| {
            let name = self.types[*other].name.as_str();
            let owner = name.split_once("::").map(|(owner, _)| owner).filter(|owner| *owner != own);
            let is_enum = |owner: &&str| self.named(owner).iter().any(|at| self.types[*at].kind == Kind::Enum);
            owner.filter(is_enum).unwrap_or(name).to_owned()
        };
        let mut reads = Vec::with_capacity(calls.len());
        for targets in calls {
            let mut read = BTreeSet::new();
            for target in targets {
                let found =
                    memo.entry(*target).or_insert_with(|| self.reached(vec![*target], &mut HashSet::new(), ARM_BUDGET));
                read.extend(found.iter().filter(|other| **other != at).map(shown));
            }
            read.remove(own);
            reads.push(read);
        }
        reads
    }

    /// The jump tables that may be the match over the variants of the enum at `at`: those of its
    /// deserializers with an arm that reads a type. `size` is the number of names in its list;
    /// without one, `lists` holds the sizes of the lists it may own, and a table of no such
    /// size is not looked at.
    ///
    /// With a list the match may also sit above the enum's own functions, in one that calls
    /// down to the reader of the variant's name: there a table counts only when one of the
    /// calls just before it goes that way.
    fn match_tables(
        &self,
        at: usize,
        size: Option<usize>,
        lists: &BTreeSet<usize>,
        graph: &CallGraph,
        memo: &mut Memo,
    ) -> Vec<Match> {
        let own = self.deserializers(at);
        let above = match size {
            Some(_) => callers_within(graph, &self.functions[at], MATCH_DEPTH),
            None => HashSet::new(),
        };
        let outside: BTreeSet<u64> = above.iter().copied().filter(|start| !own.contains(start)).collect();
        // A table may have one arm more than the enum has variants: see `agreed`.
        let fits = |count: usize| {
            size.map_or_else(
                || count >= MIN_COUNTED && (lists.contains(&count) || lists.contains(&(count - 1))),
                |size| count == size || count == size + 1,
            )
        };
        let mut tables: Vec<Match> = Vec::new();
        for (start, inside) in own.iter().map(|start| (*start, true)).chain(outside.iter().map(|start| (*start, false)))
        {
            for dispatch in dispatches(self.image, start, fits) {
                if !inside && !dispatch.before.iter().any(|called| above.contains(called)) {
                    continue;
                }
                let reads = self.arm_reads(at, &dispatch.calls, memo);
                if reads.iter().any(|read| !read.is_empty()) {
                    let calls = dispatch.reached_by_index();
                    tables.push(Match { table: dispatch.table, reads, calls, own: dispatch.calls });
                }
            }
        }
        tables
    }

    /// The unnamed list of `arms` names that belongs to the named enum at `at`, with how it was
    /// told: the only list of that length its deserializers get to. The variant's name is read
    /// a few calls below the enum, through the format's functions; a list of the same length
    /// read elsewhere is another enum's.
    fn list_of(&self, at: usize, arms: usize, enums: &[usize], graph: &CallGraph) -> Option<(usize, String)> {
        let own = self.deserializers(at);
        let reached = |list: &usize| {
            callers_within(graph, &self.functions[*list], LIST_DEPTH).iter().any(|start| own.contains(start))
        };
        let sized: Vec<usize> = enums
            .iter()
            .copied()
            .filter(|other| unnamed(&self.types[*other]) && self.types[*other].variants.len() == arms)
            .collect();
        let fits: Vec<usize> = sized.iter().copied().filter(reached).collect();
        let [list] = fits.as_slice() else { return None };
        let among = match sized.len() {
            1 => String::new(),
            lists => format!(", of the {lists} lists that long"),
        };
        Some((
            *list,
            format!(
                "its list of variant names is the one its deserializer reads{among}: as many names as the match in the deserializer has arms ({arms})"
            ),
        ))
    }

    /// Give the named enum at `at`, which has no list of variant names, the list of the unnamed
    /// enum at `list`.
    pub(super) fn adopt(&mut self, at: usize, list: usize, why: String) {
        let taken = self.types[list].clone();
        let functions = self.functions[list].clone();
        let named = &mut self.types[at];
        let carried: Vec<Variant> = std::mem::take(&mut named.variants);
        named.variants = taken.variants;
        for own in carried {
            let ident = own.ident.as_deref().map(normalized);
            let twin = named
                .variants
                .iter_mut()
                .find(|variant| ident.is_some() && variant.name.as_deref().map(normalized) == ident);
            match twin {
                Some(twin) => (twin.ident, twin.payload) = (own.ident, own.payload),
                None => named.variants.push(own),
            }
        }
        named.evidence.extend(taken.evidence);
        named.notes.retain(|note| note != NO_LIST);
        named.doubt(Confidence::Inferred, why);
        self.functions[at].extend(functions);
        self.functions[at].sort_unstable();
        self.functions[at].dedup();
    }

    /// Write down what each variant of the enum at `at` carries.
    fn carry(&mut self, at: usize, found: &Match, reached: &mut Reached<'_>) {
        let prefix = format!("{}::", self.types[at].name);
        // The enum's own struct and tuple variants, by identifier.
        let own: BTreeMap<String, Payload> = self
            .types
            .iter()
            .filter_map(|variant| {
                let ident = variant.name.strip_prefix(&prefix)?;
                let size = (!variant.fields.is_empty()).then_some(variant.fields.len());
                let payload = match variant.kind {
                    Kind::StructVariant => Payload::Struct { fields: size },
                    Kind::TupleVariant => Payload::Tuple { elements: size },
                    _ => return None,
                };
                Some((ident.to_owned(), payload))
            })
            .collect();
        let named = &mut self.types[at];
        // The variants an arm tells: the arm reads one of the enum's own variants, and no other.
        let mut told: BTreeMap<usize, String> = BTreeMap::new();
        for variant in &mut named.variants {
            let Some((index, read)) = variant.index.and_then(|index| Some((index, found.reads.get(index)?))) else {
                continue;
            };
            let is_own = |name: &&String| name.strip_prefix(&prefix).is_some_and(|ident| own.contains_key(ident));
            variant.reads.extend(read.iter().filter(|name| !is_own(name)).cloned());
            let mut mine = read.iter().filter(is_own);
            if let (Some(name), None) = (mine.next(), mine.next()) {
                told.insert(index, name[prefix.len()..].to_owned());
            }
        }
        // A variant two arms read is told by neither.
        let arms_of = |ident: &String| told.values().filter(|other| *other == ident).count();
        let twice: BTreeSet<String> = told.values().filter(|ident| arms_of(ident) > 1).cloned().collect();
        told.retain(|_, ident| !twice.contains(ident));
        // What an arm reads outweighs a name that only looks alike: `#[serde(rename = "bar")] Foo`
        // next to a variant `Bar` is `Foo`.
        let by_arm: BTreeSet<&String> = told.values().collect();
        for variant in &mut named.variants {
            let Some(index) = variant.index else { continue };
            if let Some(ident) = told.get(&index) {
                (variant.ident, variant.payload) = (Some(ident.clone()), own[ident].clone());
            } else if variant.ident.as_ref().is_some_and(|ident| by_arm.contains(ident)) {
                (variant.ident, variant.payload) = (None, Payload::UnitOrNewtype);
            }
        }
        let placed: BTreeSet<String> = named
            .variants
            .iter()
            .filter(|variant| variant.index.is_some())
            .filter_map(|variant| variant.ident.clone())
            .collect();
        named.variants.retain(|variant| {
            variant.index.is_some() || !variant.ident.as_ref().is_some_and(|ident| placed.contains(ident))
        });
        named.evidence.push(Evidence { what: "variant match", address: found.table });
        reached.fill(self.image, &found.calls, &mut named.variants);
    }

    /// Read what each variant carries from the match in its enum's deserializer, and give an
    /// enum known only by its Rust name the list of variant names that match tells apart.
    pub(super) fn link_variants(&mut self) {
        let enums: Vec<usize> = (0..self.types.len()).filter(|at| self.types[*at].kind == Kind::Enum).collect();
        if enums.is_empty() {
            return;
        }
        let graph = CallGraph::build(self.image);
        let lists: BTreeSet<usize> =
            enums.iter().filter(|at| unnamed(&self.types[**at])).map(|at| self.types[*at].variants.len()).collect();
        let mut memo = Memo::new();
        let mut reached = Reached::new(&graph);
        let mut matches: Vec<(usize, Match)> = Vec::new();
        // The named enums without a list that want each unnamed list, with why.
        let mut wanted: BTreeMap<usize, Vec<(usize, String)>> = BTreeMap::new();
        for &at in &enums {
            let found = &self.types[at];
            let size = listed(found);
            if size > 0 {
                let tables = self.match_tables(at, Some(size), &lists, &graph, &mut memo);
                matches.extend(agreed(&tables, size).map(|found| (at, found)));
            } else if !unnamed(found) && found.tagging != Some(Tagging::Untagged) {
                let tables = self.match_tables(at, None, &lists, &graph, &mut memo);
                let list =
                    sizes(&tables).into_iter().find_map(|size| Some((size, self.list_of(at, size, &enums, &graph)?)));
                if let Some((size, (list, why))) = list
                    && let Some(found) = agreed(&tables, size)
                {
                    wanted.entry(list).or_default().push((at, why));
                    matches.push((at, found));
                }
            }
        }
        // A list goes to the one enum that wants it.
        let mut taken: BTreeSet<usize> = BTreeSet::new();
        let mut renamed: BTreeMap<String, String> = BTreeMap::new();
        for (list, mut by) in wanted {
            if let (Some((at, why)), true) = (by.pop(), by.is_empty()) {
                renamed.insert(self.types[list].name.clone(), self.types[at].name.clone());
                self.adopt(at, list, why);
                taken.insert(list);
            }
        }
        self.give_read_lists(&mut matches, &mut renamed, &mut taken, &mut memo);
        // An arm found to read a list before the list got its enum's name reads that enum.
        for (at, found) in &mut matches {
            let own = &self.types[*at].name;
            for read in &mut found.reads {
                if read.iter().any(|name| renamed.contains_key(name)) {
                    let now = read.iter().map(|name| renamed.get(name).unwrap_or(name).clone());
                    *read = now.filter(|name| name != own).collect();
                }
            }
        }
        for (at, found) in &matches {
            if listed(&self.types[*at]) == found.reads.len() {
                self.carry(*at, found, &mut reached);
            }
        }
        if !taken.is_empty() {
            let mut at = 0;
            self.types.retain(|_| {
                at += 1;
                !taken.contains(&(at - 1))
            });
            let mut at = 0;
            self.functions.retain(|_| {
                at += 1;
                !taken.contains(&(at - 1))
            });
            self.readers = readers(&self.functions);
        }
    }
}
