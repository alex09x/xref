/*
 * XRef — serde type shapes: the match over an enum's variants and what each arm calls
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A derived enum deserializer reads the variant's name and then goes through a `match` over
//! the variant. With enough variants it is a jump table with one arm per variant, in
//! declaration order, and the arm of a newtype variant calls the deserializer of what the
//! variant carries:
//!
//! ```text
//! call <__Field as Deserialize>::deserialize   ; which variant
//! movsxd rax, dword ptr [rcx+rax*4]            ; its index picks the arm
//! ...
//! arm 2:  call <Transfer as Deserialize>::deserialize
//! ```
//!
//! So the arms name the payload type of each variant, and their number tells which list of
//! variant names belongs to an enum the binary names only in a text.
//!
//! The blocks of an arm are not laid out together, so an arm is what control reaches from its
//! start, and a call is the arm's own only when no other arm reaches it: the code after the
//! match and the shared error exits belong to none.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use iced_x86::{FlowControl, Instruction};

use super::code::Body;
use crate::graph::{CallGraph, call_target};
use crate::image::Image;
use crate::tables::{Table, tables};

/// A `match` with fewer arms is compiled to compares, not to a table.
const MIN_ARMS: usize = 2;
/// Calls before a table kept as the ones that may have read what it is over.
const CALLS_BEFORE: usize = 3;
/// A function with more callers is a shared helper: its callers are not followed.
const MAX_CALLERS: usize = 16;

/// The target of a call out of a function, with the arms of a table that reach the call.
pub type Reached = (u64, Vec<u64>);

/// One jump table of a function and, for each index, the functions its arm calls.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dispatch {
    pub table: u64,
    /// Targets of the last calls before the table's jump, nearest first.
    pub before: Vec<u64>,
    pub calls: Vec<Vec<u64>>,
    /// The arm each index jumps to.
    pub arms: Vec<u64>,
    /// Every call out of the function an arm reaches, with the arms that reach it.
    pub leaving: Vec<Reached>,
}

impl Dispatch {
    /// [`Self::calls`] of a table whose first `variants` indices are the variants of an enum. An
    /// index past them fills the table out: it is no variant, so the arm it jumps to, and what
    /// that arm reaches, is taken from no variant.
    pub fn calls_within(&self, variants: usize) -> Vec<Vec<u64>> {
        let live = &self.arms[..variants.min(self.arms.len())];
        let known: HashSet<u64> = live.iter().copied().collect();
        let mut own: Vec<BTreeSet<u64>> = vec![BTreeSet::new(); live.len()];
        for (target, reaching) in &self.leaving {
            let mut among = reaching.iter().filter(|arm| known.contains(arm));
            let (Some(arm), None) = (among.next(), among.next()) else { continue };
            // Two variants that share one arm share its calls: they are the own calls of neither.
            let mut indices = live.iter().enumerate().filter(|(_, other)| *other == arm).map(|(index, _)| index);
            if let (Some(index), None) = (indices.next(), indices.next()) {
                own[index].insert(*target);
            }
        }
        own.into_iter().map(|targets| targets.into_iter().collect()).collect()
    }

    /// For each index, every call out of the function its arm reaches, in code order. Variants
    /// that carry one type often share the code that reads it: each arm sets its tag and jumps
    /// on into that code.
    pub fn reached_by_index(&self) -> Vec<Vec<u64>> {
        let mut by_index = vec![Vec::new(); self.arms.len()];
        for (target, reaching) in &self.leaving {
            for (index, arm) in self.arms.iter().enumerate() {
                if reaching.contains(arm) {
                    by_index[index].push(*target);
                }
            }
        }
        by_index
    }

    /// How many of the first `variants` indices have an arm that calls a function the arm of no
    /// other variant reaches, at any of its call sites. [`Self::calls_within`] goes by the call
    /// site: a function one arm calls from its own code is listed for it, even when another arm
    /// calls the same function elsewhere. This count goes by the function.
    pub fn distinct_within(&self, variants: usize) -> usize {
        let live = &self.arms[..variants.min(self.arms.len())];
        let known: HashSet<u64> = live.iter().copied().collect();
        let mut reaching: HashMap<u64, BTreeSet<u64>> = HashMap::new();
        for (target, arms) in &self.leaving {
            reaching.entry(*target).or_default().extend(arms.iter().filter(|arm| known.contains(arm)));
        }
        let alone: HashSet<u64> = reaching.values().filter(|arms| arms.len() == 1).flatten().copied().collect();
        // An arm two variants share is the arm of neither.
        let unshared = |arm: &&u64| live.iter().filter(|other| other == arm).count() == 1;
        live.iter().filter(|arm| alone.contains(arm)).filter(unshared).count()
    }
}

/// For each index of `table`, the functions its arm calls and no other arm does, and every call
/// out of the function with the arms that reach it. The other tables of the function are
/// followed: a match inside an arm belongs to the arm. The table's own jump is not, or an arm of
/// a match in a loop would reach every other arm.
fn arm_calls(body: &Body, table: &Table, leaving: &[(usize, u64)]) -> (Vec<Vec<u64>>, Vec<Reached>) {
    let own = body.jump_through(table);
    let nested: HashMap<usize, Vec<usize>> =
        body.jumps.iter().filter(|(at, _)| Some(**at) != own).map(|(at, arms)| (*at, arms.clone())).collect();
    let starts: BTreeSet<u64> = table.arms.iter().copied().collect();
    let reach: BTreeMap<u64, Vec<bool>> =
        starts.iter().filter_map(|arm| Some((*arm, body.flood_with(body.at(*arm)?, &nested)))).collect();
    let mut arms_reaching = vec![0_u32; body.listing.len()];
    for reached in reach.values() {
        for (count, hit) in arms_reaching.iter_mut().zip(reached) {
            *count += u32::from(*hit);
        }
    }
    let own = |arm: &u64| {
        // Two indices that share one arm share its calls: they are the own calls of neither.
        let shared = table.arms.iter().filter(|other| *other == arm).count() > 1;
        let Some(reached) = reach.get(arm).filter(|_| !shared) else { return Vec::new() };
        let alone = leaving.iter().filter(|(at, _)| reached[*at] && arms_reaching[*at] == 1);
        alone.map(|(_, target)| *target).collect::<BTreeSet<u64>>().into_iter().collect()
    };
    let reaching =
        |at: usize| reach.iter().filter(|(_, reached)| reached[at]).map(|(arm, _)| *arm).collect::<Vec<u64>>();
    let reached_by = leaving.iter().map(|(at, target)| (*target, reaching(*at))).filter(|(_, arms)| !arms.is_empty());
    (table.arms.iter().map(own).collect(), reached_by.collect())
}

/// The jump tables of the function at `start` whose number of arms is `wanted`, each with what
/// its arms call.
pub fn dispatches(image: &Image, start: u64, wanted: impl Fn(usize) -> bool) -> Vec<Dispatch> {
    let Some(function) = image.function_at(start) else { return Vec::new() };
    let found = tables(image, &function);
    let wanted = |table: &&Table| table.arms.len() >= MIN_ARMS && wanted(table.arms.len());
    if !found.iter().any(|table| wanted(&table)) {
        return Vec::new();
    }
    let body = Body::new(image, &function).with_tables(&found).with_dead_ends(image);
    // A call or a jump out of the function, also one through a pointer the image holds.
    let calls =
        |instruction: &Instruction| matches!(instruction.flow_control(), FlowControl::Call | FlowControl::IndirectCall);
    let outside = |instruction: &Instruction| {
        let flows = instruction.flow_control() != FlowControl::Next;
        flows.then(|| call_target(image, instruction)).flatten().filter(|to| !function.contains(to))
    };
    let leaving: Vec<(usize, u64)> =
        body.listing.iter().enumerate().filter_map(|(at, instruction)| Some((at, outside(instruction)?))).collect();
    let called: Vec<(u64, u64)> = body
        .listing
        .iter()
        .filter(|instruction| calls(instruction))
        .filter_map(|instruction| Some((instruction.ip(), call_target(image, instruction)?)))
        .collect();
    let before = |load: u64| {
        let earlier = called.iter().rev().filter(|(ip, _)| *ip < load);
        earlier.take(CALLS_BEFORE).map(|(_, target)| *target).collect()
    };
    found
        .iter()
        .filter(wanted)
        .map(|table| {
            let (calls, reached) = arm_calls(&body, table, &leaving);
            Dispatch {
                table: table.base,
                before: before(table.dispatch),
                calls,
                arms: table.arms.clone(),
                leaving: reached,
            }
        })
        .collect()
}

/// The functions `starts` and every function that gets to one of them within `depth` calls.
pub fn callers_within(graph: &CallGraph, starts: &[u64], depth: usize) -> HashSet<u64> {
    let mut seen: HashSet<u64> = starts.iter().copied().collect();
    let mut level: Vec<u64> = starts.to_vec();
    for _ in 0..depth {
        let mut next = Vec::new();
        for start in level {
            let sites = graph.callers.get(&start).map_or(&[][..], Vec::as_slice);
            let callers: BTreeSet<u64> = sites.iter().map(|(_, caller)| *caller).collect();
            if callers.len() <= MAX_CALLERS {
                next.extend(callers.into_iter().filter(|caller| seen.insert(*caller)));
            }
        }
        level = next;
    }
    seen
}
