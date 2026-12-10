/*
 * XRef — AArch64: the call graph `path` and `tree` walk
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! The arm64 side of [`crate::graph::CallGraph`]: the edges are the calls and tail jumps `calls`
//! lists, read from [`super::flow::facts`]. A call through a slot holding a function pointer is an
//! edge to that function; an `adr` or `adrp` and `add` naming a function's start takes its
//! address; a call through a register with no known slot is unresolved.

use std::collections::HashSet;
use std::ops::Range;

use rayon::prelude::*;

use super::decode::Kind;
use super::flow::Fact;
use super::listing::{function_facts, is_call};
use crate::graph::CallGraph;
use crate::image::{Image, Slot};
use crate::locations::Location;

enum Site {
    Edge(u64, u64, u64),
    Unresolved(u64, u64),
    Taken(u64, u64),
    SlotCalled(u64),
    SlotRead(u64),
}

/// Where a call or jump goes: its direct target, or the function a pointer slot it goes through
/// holds.
fn target(image: &Image, fact: &Fact) -> Option<u64> {
    fact.target().or_else(|| match fact.via.and_then(|slot| image.slot(slot)) {
        Some(Slot::Pointer(target)) => Some(target),
        _ => None,
    })
}

fn sites(image: &Image, function: &Range<u64>) -> Vec<Site> {
    let mut out = Vec::new();
    for fact in function_facts(image, function) {
        let call = is_call(&fact, function);
        if let Some(slot) = fact.via.filter(|slot| image.slot(*slot).is_some()) {
            out.push(Site::SlotCalled(slot));
        }
        if let Some(place) = fact.memory.filter(|place| image.slot(*place).is_some()) {
            // The load of the slot a call then goes through is part of the call.
            out.push(Site::SlotRead(place));
        }
        let callee = target(image, &fact).and_then(|at| image.function_at(at));
        if call && let Some(callee) = callee {
            out.push(Site::Edge(function.start, fact.ip, callee.start));
        } else if call {
            let import = fact.via.is_some_and(|slot| matches!(image.slot(slot), Some(Slot::Import(_))))
                || fact.target().is_some_and(|at| super::listing::stub_import(image, at).is_some());
            if !import && matches!(fact.kind, Kind::IndirectCall(_)) {
                out.push(Site::Unresolved(function.start, fact.ip));
            }
        } else if matches!(fact.kind, Kind::Adr { .. } | Kind::AddImm { .. })
            && let Some(at) = fact.memory
            && image.function_at(at).is_some_and(|f| f.start == at)
        {
            out.push(Site::Taken(at, fact.ip));
        }
    }
    out
}

/// The call graph of an arm64 image.
pub fn build(image: &Image) -> CallGraph {
    let found: Vec<Site> = image.functions.par_iter().flat_map_iter(|f| sites(image, f)).collect();
    let mut graph = CallGraph::default();
    let mut read_for_calls = HashSet::new();
    for site in found {
        match site {
            Site::Edge(from, ip, to) => {
                graph.callees.entry(from).or_default().push((ip, to));
                graph.callers.entry(to).or_default().push((ip, from));
            }
            Site::Unresolved(caller, ip) => graph.unresolved.entry(caller).or_default().push(ip),
            Site::Taken(target, ip) => graph.taken.entry(target).or_default().push(ip),
            Site::SlotCalled(slot) => {
                graph.slots_called.insert(slot);
                read_for_calls.insert(slot);
            }
            Site::SlotRead(slot) => {
                graph.slots_read.insert(slot);
            }
        }
    }
    // A slot loaded only to be called through is called, not read as data.
    graph.slots_read.retain(|slot| !read_for_calls.contains(slot));
    for list in graph.callees.values_mut().chain(graph.callers.values_mut()) {
        list.sort_unstable();
    }
    graph
}

/// The first source location a function's code names, as `tree` prints it.
pub fn first_location<'a>(image: &Image, all: &'a [Location], function: &Range<u64>) -> Option<&'a Location> {
    function_facts(image, function)
        .iter()
        .find_map(|fact| fact.memory.and_then(|memory| crate::source::location_at(all, memory)))
}
