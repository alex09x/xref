/*
 * XRef — route: where a variant name is written and read, grouped into enums
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! The writers of a name are the functions whose jump table writes it for one index (a
//! `Serialize`, `Display` or `Debug` impl, read by [`Names::collect`]); its readers are the
//! `VARIANTS` arrays holding it. Lists of names that agree index by index are one enum
//! ([`agree`]).

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use rayon::prelude::*;

use crate::image::Image;
use crate::origin::dispatch::Tag;
use crate::scan::{Query, search};
use crate::schema::enums::{VariantArray, unnamed};
use crate::variant_names::Names;

/// A function writing the name for one index of its largest jump table.
pub struct Writer {
    pub function: u64,
    pub table: u64,
    pub index: usize,
    pub tag: Option<Tag>,
    /// The names it writes per index of the table.
    pub names: Vec<Vec<String>>,
}

/// A `VARIANTS` array holding the name.
pub struct Reader {
    pub address: u64,
    pub position: usize,
    pub functions: Vec<u64>,
    pub names: Vec<String>,
}

/// Writers and arrays whose lists of names agree.
pub struct Enum {
    pub label: String,
    pub variants: usize,
    /// The name's index.
    pub index: usize,
    pub writers: Vec<Writer>,
    pub readers: Vec<Reader>,
}

/// Code references to the exact text `name`, and the functions they are in.
pub fn references(image: &Image, name: &str) -> (usize, Vec<Range<u64>>) {
    let mut found = image.find(name.as_bytes());
    if found.is_empty() {
        return (0, Vec::new());
    }
    found.sort_unstable();
    found.dedup();
    let hits = search(image, &Query::Ref(found));
    let functions: BTreeMap<u64, Range<u64>> =
        hits.iter().map(|hit| (hit.function.start, hit.function.clone())).collect();
    (hits.len(), functions.into_values().collect())
}

/// The functions among `functions` whose names, per index of their largest table, give `name`
/// to an index. `readers` pass a `VARIANTS` array: they compare names, they do not write them.
pub fn writers(image: &Image, functions: &[Range<u64>], name: &str, readers: &BTreeSet<u64>) -> Vec<Writer> {
    let mut found: Vec<Writer> = functions
        .par_iter()
        .filter(|function| !readers.contains(&function.start))
        .filter_map(|function| {
            let names = Names::collect(image, function).ok()?;
            let index = names.names().iter().position(|arm| arm.iter().any(|n| n == name))?;
            let written = names.names().to_vec();
            Some(Writer { function: names.function, table: names.table, index, tag: names.tag, names: written })
        })
        .collect();
    found.sort_by_key(|w| w.function);
    found
}

/// The `VARIANTS` arrays holding `name`.
pub fn readers(arrays: &[VariantArray], name: &str) -> Vec<Reader> {
    arrays
        .iter()
        .filter_map(|array| {
            let position = array.names.iter().position(|n| n == name)?;
            Some(Reader {
                address: array.place,
                position,
                functions: array.functions.clone(),
                names: array.names.clone(),
            })
        })
        .collect()
}

/// Arms a writer's table may have past the last variant: they name nothing.
const EXTRA_ARMS: usize = 2;
/// Of this many indices, one may be named differently by two lists of one enum: a `Display` words
/// a variant another way than the `Serialize` does.
const ONE_IN: usize = 16;

/// The names one writer or one array gives each index, and the index it gives the name.
#[derive(Clone)]
pub struct Listing {
    pub names: Vec<Vec<String>>,
    pub index: usize,
}

/// Two lists are one enum when they give the name the same index, the longer one names nothing
/// past the end of the shorter, and they name the same variant at every index where both have a
/// name (an arm of a writer may name nothing), but for one index in [`ONE_IN`]. One of the two
/// may be the names of a group so far, several per index. A longer list with names of its own
/// past the end is looked at by [`join_continued`].
pub fn agree(a: &Listing, b: &Listing) -> bool {
    let (short, long) = if a.names.len() <= b.names.len() { (a, b) } else { (b, a) };
    long.names[short.names.len()..].iter().all(Vec::is_empty) && same_start(short, long)
}

/// `long` names what `short` names, index by index, and has up to [`EXTRA_ARMS`] indices more.
fn same_start(short: &Listing, long: &Listing) -> bool {
    let differ =
        |(x, y): &(&Vec<String>, &Vec<String>)| !x.is_empty() && !y.is_empty() && !x.iter().any(|n| y.contains(n));
    short.index == long.index
        && long.names.len() - short.names.len() <= EXTRA_ARMS
        && short.names.iter().zip(&long.names).filter(differ).count() <= short.names.len() / ONE_IN
}

/// `long` goes on where `short` ends, with names of its own.
fn continues(short: &Listing, long: &Listing) -> bool {
    short.names.len() < long.names.len() && same_start(short, long)
}

/// Joins the groups one list short of each other. A writer's table may leave its last variants to
/// a branch before it, and a `VARIANTS` array leaves out a variant that is never read. So a group
/// of writers alone joins the one group whose array continues each of its lists, and a group of
/// arrays alone the one group of writers alone that continues it. Lists of one kind as long as
/// each other are grouped before this, so an enum that only starts like another keeps its own.
/// The first `writers` lists are the writers'.
fn join_continued(groups: &mut Vec<Vec<usize>>, lists: &[Listing], writers: usize) {
    let array = |at: &usize| *at >= writers;
    for arrays_join in [false, true] {
        // Decided on the groups as they are and applied afterwards, so the order of the groups
        // does not change the answer.
        let target = |from: usize| {
            let continued_in = |to: &usize| {
                let longer = |i: &usize, j: &usize| array(j) != arrays_join && continues(&lists[*i], &lists[*j]);
                let goes_on = |i: &usize| groups[*to].iter().any(|j| longer(i, j));
                *to != from && groups[*to].iter().any(array) != arrays_join && groups[from].iter().all(goes_on)
            };
            let one_kind = groups[from].iter().all(|i| array(i) == arrays_join);
            let mut found = (0..groups.len()).filter(continued_in);
            match (one_kind, found.next(), found.next()) {
                (true, Some(to), None) => Some((from, to)),
                _ => None,
            }
        };
        let proposed: Vec<(usize, usize)> = (0..groups.len()).filter_map(target).collect();
        for &(from, to) in &proposed {
            // Two groups that would join the same one stay apart: which of them it continues is
            // not known.
            if proposed.iter().filter(|(_, other)| *other == to).count() == 1 {
                let joining = std::mem::take(&mut groups[from]);
                groups[to].extend(joining);
            }
        }
        groups.retain(|group| !group.is_empty());
    }
}

/// One list per source: the writers first, then the readers.
enum Source {
    Writer(Writer),
    Reader(Reader),
}

impl Source {
    fn listing(&self) -> Listing {
        match self {
            Self::Writer(w) => Listing { names: w.names.clone(), index: w.index },
            Self::Reader(r) => Listing { names: r.names.iter().map(|n| vec![n.clone()]).collect(), index: r.position },
        }
    }
}

/// Adds the names `from` gives each index to those of `into`.
fn merge(into: &mut Listing, from: &Listing) {
    if into.names.len() < from.names.len() {
        into.names.resize(from.names.len(), Vec::new());
    }
    for (held, names) in into.names.iter_mut().zip(&from.names) {
        for name in names {
            if !held.contains(name) {
                held.push(name.clone());
            }
        }
    }
}

/// For each list, the first list of its group. The first `writers` lists are the writers'. The
/// arrays are placed first, because an array names every index with the name read from the wire,
/// then the writers that name most indices. A list joins the one group whose names so far it
/// agrees with. With no such group it starts one, and so it does with several: a writer that
/// leaves out the index two enums differ in belongs to neither, and does not make them one.
pub fn group(lists: &[Listing], writers: usize) -> Vec<usize> {
    let named = |at: usize| lists[at].names.iter().filter(|arm| !arm.is_empty()).count();
    let mut order: Vec<usize> = (0..lists.len()).collect();
    order.sort_by_key(|&at| (at < writers, Reverse(named(at)), at));
    // The names of each group so far, and its lists.
    let mut groups: Vec<(Listing, Vec<usize>)> = Vec::new();
    for at in order {
        let mut fits = (0..groups.len()).filter(|&g| agree(&lists[at], &groups[g].0));
        if let (Some(only), None) = (fits.next(), fits.next()) {
            merge(&mut groups[only].0, &lists[at]);
            groups[only].1.push(at);
        } else {
            groups.push((lists[at].clone(), vec![at]));
        }
    }
    let mut first = vec![0; lists.len()];
    for (_, members) in &groups {
        let lowest = members.iter().copied().min().unwrap_or_default();
        for &at in members {
            first[at] = lowest;
        }
    }
    first
}

/// The names of the first `variants` indices of a group: the array's name when there is one, else
/// a writer's.
fn label_names(lists: &[&Listing], variants: usize) -> Vec<String> {
    (0..variants)
        .map(|at| {
            // The readers come last; a writer's first literal of an arm is the variant's name.
            let named = lists.iter().rev().find_map(|list| list.names.get(at)?.first());
            named.cloned().unwrap_or_else(|| "?".to_owned())
        })
        .collect()
}

/// The enums the writers and readers form. An enum has the variants its lists name: the arms a
/// writer's table has past the last name are no variants.
pub fn enums(writers: Vec<Writer>, readers: Vec<Reader>) -> Vec<Enum> {
    let written = writers.len();
    let sources: Vec<Source> =
        writers.into_iter().map(Source::Writer).chain(readers.into_iter().map(Source::Reader)).collect();
    let lists: Vec<Listing> = sources.iter().map(Source::listing).collect();
    let roots = group(&lists, written);
    let mut by_root: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (at, root) in roots.iter().enumerate() {
        by_root.entry(*root).or_default().push(at);
    }
    let mut groups: Vec<Vec<usize>> = by_root.into_values().collect();
    join_continued(&mut groups, &lists, written);
    let mut members: Vec<Option<Source>> = sources.into_iter().map(Some).collect();
    let named = |list: &&Listing| list.names.iter().rposition(|arm| !arm.is_empty()).map_or(0, |last| last + 1);
    groups
        .iter_mut()
        .map(|at| {
            at.sort_unstable();
            let group_lists: Vec<&Listing> = at.iter().map(|&i| &lists[i]).collect();
            let variants = group_lists.iter().map(named).max().unwrap_or(0);
            let mut found = Enum {
                label: unnamed(&label_names(&group_lists, variants)),
                variants,
                index: group_lists.first().map_or(0, |list| list.index),
                writers: Vec::new(),
                readers: Vec::new(),
            };
            for &i in at.iter() {
                let Some(source) = members[i].take() else { continue };
                match source {
                    Source::Writer(w) => found.writers.push(w),
                    Source::Reader(r) => found.readers.push(r),
                }
            }
            found
        })
        .collect()
}
