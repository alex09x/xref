/*
 * XRef — serde type shapes: what the code of a region reads, in the order it reads it
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A visitor goes as `&dyn Expected` into the error of a wrong input, so the code that reads a
//! value loads the visitor's vtable on the way to that error, and the vtable tells what the
//! visitor expects (see `catalog::expects`). The value a function reads is a value of its own
//! where the function is called. In the order control comes to them, the texts and the calls
//! spell the value out: `a sequence`, `a tuple of size 2`, a call that reads a string, `u32`.

use std::collections::HashMap;

use iced_x86::{Code, FlowControl};

use super::null::{Null, null_checks};
use super::regions::Region;
use crate::graph::call_target;
use crate::image::Image;
use crate::schema::code::{Body, in_cycles};
use crate::schema::value::Value;

/// Blocks walked back from the load of a text to the first branch that leads to it.
const BLOCKS_BACK: usize = 3;

/// One thing a region shows about the value it reads.
#[derive(Clone, Debug)]
pub enum Sign {
    /// The code of this visitor is in the region.
    Opens(Value),
    /// The list of names or the text of an enum: the code of its visitor is in the region too,
    /// and the text may come only after everything the visitor reads.
    Within(Value),
    /// A null is looked for, and a value is read when there is none. The instructions that run after
    /// a null are marked: a value read there too is read whatever the check says.
    Null(Vec<bool>),
    /// A function is called: it may read a value.
    Calls(u64),
}

#[derive(Clone, Debug)]
pub struct Event {
    pub at: usize,
    /// Its place in the order control goes through the region.
    place: usize,
    /// It is read again and again: in a loop of the region.
    pub looped: bool,
    pub sign: Sign,
}

/// The place of each instruction of `region` in an order that puts what comes before on every way
/// first, loops aside.
fn places(body: &Body, region: &Region) -> Vec<usize> {
    let mut place = vec![usize::MAX; body.listing.len()];
    for (at, instruction) in body.forward_order(&region.start, &region.reached).into_iter().enumerate() {
        place[instruction] = at;
    }
    place
}

/// The instructions of `region` from which control may come to `to`.
fn leading(before: &[Vec<usize>], region: &Region, to: usize) -> Vec<bool> {
    let mut found = vec![false; before.len()];
    let mut pending = vec![to];
    while let Some(at) = pending.pop() {
        if region.reached[at] && !std::mem::replace(&mut found[at], true) {
            pending.extend(&before[at]);
        }
    }
    found
}

/// The instructions of `region` control may come to from `from`.
fn following(body: &Body, region: &Region, from: usize) -> Vec<bool> {
    let mut found = vec![false; region.reached.len()];
    let mut pending = vec![from];
    while let Some(at) = pending.pop() {
        if region.reached[at] && !std::mem::replace(&mut found[at], true) {
            pending.extend(body.next_of(at));
        }
    }
    found
}

/// Whether something read again and again, as the elements of a list are, leads to `inner` and
/// not to `outer`: then `inner` is read inside what `outer` opens.
fn nested(leading: &HashMap<usize, Vec<bool>>, looped: &[bool], outer: usize, inner: usize) -> bool {
    let (Some(to_outer), Some(to_inner)) = (leading.get(&outer), leading.get(&inner)) else { return false };
    (0..looped.len()).any(|at| looped[at] && to_inner[at] && !to_outer[at])
}

const fn is_list(value: &Value) -> bool {
    matches!(value.kind.as_bytes(), b"seq" | b"map" | b"array" | b"other")
}

/// What `region` shows, in the order control comes to it.
pub fn events(image: &Image, body: &Body, region: &Region, title: impl Fn(u64) -> Option<Value>) -> Vec<Event> {
    let place = places(body, region);
    let before = body.all_predecessors();
    let looped = in_cycles(body, &region.reached);
    // A text is loaded on the way to an error, which may be laid out anywhere: it stands where the
    // first branch to that error does.
    let decided = |at: usize| {
        let mut first: Option<(usize, usize)> = None;
        let mut pending = vec![(body.block_start(at), 0)];
        while let Some((block, depth)) = pending.pop() {
            for from in before[block].iter().copied().filter(|from| region.reached[*from]) {
                if region.onward[from] {
                    first = Some(first.map_or((place[from], from), |known| known.min((place[from], from))));
                }
                let branches = body.listing[from].flow_control() == FlowControl::ConditionalBranch;
                if !branches && depth < BLOCKS_BACK {
                    pending.push((body.block_start(from), depth + 1));
                }
            }
        }
        // Straight code loads a text too: the visitor is passed on.
        first.or_else(|| region.onward[at].then_some((place[at], at)))
    };
    let mut found: Vec<Event> = Vec::new();
    for (at, insn) in body.listing.iter().enumerate().filter(|(at, _)| region.reached[*at]) {
        let sign = if insn.code() == Code::Lea_r64_m && insn.is_ip_rel_memory_operand() {
            // A type of the binary may be named only by an error at the end of its visitor.
            title(insn.ip_rel_memory_address())
                .map(|value| if value.kind == "type" { Sign::Within(value) } else { Sign::Opens(value) })
        } else if insn.flow_control() != FlowControl::Next && region.onward[at] {
            call_target(image, insn).filter(|target| !body.function.contains(target)).map(Sign::Calls)
        } else {
            None
        };
        let Some(sign) = sign else { continue };
        // After an error the code may go on to something else: that is no part of this read.
        let by = if matches!(sign, Sign::Calls(_)) { Some((place[at], at)) } else { decided(at) };
        found.extend(by.map(|(place, by)| Event { at, place, looped: looped[by], sign }));
    }
    for Null { at, equal } in null_checks(body, region) {
        let after = body.flood_at(equal, &[at]);
        found.push(Event { at, place: place[at], looped: looped[at], sign: Sign::Null(after) });
    }
    let rank = |sign: &Sign| usize::from(!matches!(sign, Sign::Opens(_) | Sign::Within(_)));
    found.sort_by_key(|event| (event.place, rank(&event.sign), event.at));
    settle(body, region, &before, &looped, found)
}

/// Keep one of the signs that repeat, and put the names of the binary's types where their
/// visitors begin.
///
/// A visitor names itself in every error it may give, so one text comes many times: it counts
/// again only inside a list, where a list of lists reads another. An enum is named by the error
/// of an unknown variant, after every variant was tried: it goes before anything it reads, right
/// after the list it is an element of.
fn settle(body: &Body, region: &Region, before: &[Vec<usize>], looped: &[bool], events: Vec<Event>) -> Vec<Event> {
    let repeats = |event: &Event| match &event.sign {
        Sign::Opens(value) => {
            let same = |other: &&Event| matches!(&other.sign, Sign::Opens(seen) if seen == value);
            events.iter().filter(same).count() > 1
        }
        Sign::Within(_) => true,
        Sign::Null(_) | Sign::Calls(_) => false,
    };
    if !events.iter().any(repeats) {
        return events;
    }
    let marks = events.iter().filter(|event| matches!(event.sign, Sign::Opens(_) | Sign::Within(_)));
    let leading: HashMap<usize, Vec<bool>> = marks.map(|event| (event.at, leading(before, region, event.at))).collect();
    // A type goes among the lists around it, so those are looked at first.
    let (types, rest): (Vec<Event>, Vec<Event>) =
        events.into_iter().partition(|event| matches!(event.sign, Sign::Within(_)));
    let mut kept: Vec<Event> = Vec::new();
    for event in rest.into_iter().chain(types) {
        match &event.sign {
            Sign::Opens(value) => {
                let same = |other: &&Event| matches!(&other.sign, Sign::Opens(seen) if seen == value);
                let last = kept.iter().rev().find(same);
                let again = last.is_none_or(|last| is_list(value) && nested(&leading, looped, last.at, event.at));
                if again {
                    kept.push(event);
                }
            }
            Sign::Within(value) => {
                let same = |other: &Event| matches!(&other.sign, Sign::Within(seen) if seen == value);
                if kept.iter().any(same) {
                    continue;
                }
                // Loaded ahead of the loop over a list, the name is not on the way to an error: what it
                // still leads to is read inside the type, and a list it no longer leads to is around it.
                let leads = following(body, region, event.at);
                let ahead = (0..leads.len()).any(|at| leads[at] && looped[at]);
                let outer = |other: &Event| match &other.sign {
                    Sign::Opens(opened) if is_list(opened) && ahead => !leads[other.at],
                    Sign::Opens(opened) if is_list(opened) => nested(&leading, looped, other.at, event.at),
                    // The check for a null comes before the value it stands for.
                    Sign::Null(after) => other.place < event.place && !after[event.at],
                    _ => false,
                };
                let place = kept.iter().rposition(outer).map_or(0, |at| at + 1);
                kept.insert(place, event);
            }
            Sign::Null(_) | Sign::Calls(_) => kept.push(event),
        }
    }
    kept
}
