/*
 * XRef — AArch64: references, branches, calls, listings and source lines of functions
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! The arm64 side of `refs`, `callers`, `calls`, `asm` and `src`: the same rows as on x86-64,
//! read from [`super::flow::facts`].

use std::io::Write;
use std::ops::Range;

use rayon::prelude::*;

use super::decode::Kind;
use super::flow::{Fact, facts};
use super::text::format;
use crate::commands::{Res, function};
use crate::image::{Image, Slot};
use crate::scan::{Hit, Query};

/// The facts of one function, or none when its bytes are not in the file.
pub fn function_facts(image: &Image, range: &Range<u64>) -> Vec<Fact> {
    image.code(range).map(|bytes| facts(bytes, range.start)).unwrap_or_default()
}

/// Whether `fact` answers `query`: a named address for `Ref`, a direct target for `Branch`.
/// Immediates and displacements need the function around the instruction: see
/// [`super::search::search_in`].
pub fn matches(query: &Query, fact: &Fact) -> bool {
    match query {
        Query::Ref(targets) => fact.memory.is_some_and(|memory| targets.binary_search(&memory).is_ok()),
        Query::Branch(target) => fact.target() == Some(*target),
        Query::Imm { .. } | Query::Disp { .. } => false,
    }
}

/// Every instruction of `functions` answering `query`, by address.
pub fn search_in(image: &Image, functions: &[Range<u64>], query: &Query) -> Vec<Hit> {
    if matches!(query, Query::Imm { .. } | Query::Disp { .. }) {
        return super::search::search_in(image, functions, query);
    }
    let mut hits: Vec<Hit> = functions
        .par_iter()
        .flat_map_iter(|range| {
            let found = function_facts(image, range);
            found
                .into_iter()
                .filter(|fact| matches(query, fact))
                .map(|fact| {
                    let access = fact.access().filter(|_| matches!(query, Query::Ref(_)));
                    Hit { ip: fact.ip, function: range.clone(), memory: fact.memory, access, text: format(&fact) }
                })
                .collect::<Vec<_>>()
        })
        .collect();
    hits.sort_by_key(|hit| hit.ip);
    hits.dedup_by_key(|hit| hit.ip);
    hits
}

/// The import a stub at `target` jumps to: a Mach-O stub the indirect symbol table names, or a
/// stub loading a slot and branching through it (`adrp`, `ldr`, `br`).
pub fn stub_import(image: &Image, target: u64) -> Option<&str> {
    if let Some(Slot::Import(name)) = image.slot(target) {
        return Some(name);
    }
    let bytes = image.read(target, 16)?;
    facts(bytes, target).iter().find_map(|fact| match (fact.kind, fact.via.and_then(|slot| image.slot(slot))) {
        (Kind::IndirectJump(_), Some(Slot::Import(name))) => Some(name),
        _ => None,
    })
}

/// A code address with the function or import stub it starts or lies in.
pub fn describe_code(image: &Image, target: u64) -> String {
    match image.function_at(target) {
        Some(f) if f.start == target => format!("{target:#x}"),
        Some(f) => format!("{target:#x} (in {:#x}+{:#x})", f.start, target - f.start),
        None => stub_import(image, target).map_or_else(
            || format!("{target:#x} (no function)"),
            |name| format!("{target:#x} ({})", crate::names::shown(name)),
        ),
    }
}

/// Where a call or jump goes: a direct target, the slot its register was loaded from, or the
/// register.
pub fn describe_branch(image: &Image, fact: &Fact) -> String {
    if let Some(target) = fact.target() {
        return describe_code(image, target);
    }
    match fact.via.map(|place| (place, image.slot(place))) {
        Some((place, Some(Slot::Import(name)))) => format!("{} via {place:#x}", crate::names::shown(name)),
        Some((place, Some(Slot::Pointer(target)))) => format!("{} via {place:#x}", describe_code(image, target)),
        Some((place, None)) => format!("[{place:#x}]"),
        None => format!("indirect: {}", format(fact)),
    }
}

/// A call, a jump leaving `function` (a tail call), or a jump through a loaded slot.
pub fn is_call(fact: &Fact, function: &Range<u64>) -> bool {
    match fact.kind {
        Kind::Call(_) | Kind::IndirectCall(_) => true,
        Kind::Jump(target) => !function.contains(&target),
        Kind::IndirectJump(_) => fact.via.is_some(),
        _ => false,
    }
}

pub fn calls(image: &Image, addr: u64, out: &mut dyn Write) -> Res {
    let f = function(image, addr)?;
    let found = function_facts(image, &f);
    writeln!(out, "function {:#x}..{:#x}", f.start, f.end)?;
    let mut count = 0;
    for fact in found.iter().filter(|fact| is_call(fact, &f)) {
        let kind = if matches!(fact.kind, Kind::Call(_) | Kind::IndirectCall(_)) { "call" } else { "jump" };
        writeln!(out, "{:#x}  {kind} {}", fact.ip, describe_branch(image, fact))?;
        count += 1;
    }
    writeln!(out, "{count} calls")?;
    Ok(())
}

fn annotation(image: &Image, fact: &Fact, function: &Range<u64>) -> Option<String> {
    if is_call(fact, function) {
        return Some(describe_branch(image, fact));
    }
    let place = fact.memory?;
    match image.slot(place) {
        Some(Slot::Import(name)) => Some(crate::names::shown(name)),
        Some(Slot::Pointer(target)) => Some(
            image.preview(target).map_or_else(|| format!("-> {target:#x}"), |text| format!("-> {target:#x} {text:?}")),
        ),
        None => image.preview(place).map(|text| format!("{text:?}")),
    }
}

pub fn asm(image: &Image, addr: u64, from: Option<u64>, to: Option<u64>, out: &mut dyn Write) -> Res {
    let f = function(image, addr)?;
    let shown = from.unwrap_or(f.start)..to.unwrap_or(f.end);
    writeln!(out, "function {:#x}..{:#x}", f.start, f.end)?;
    for fact in function_facts(image, &f).iter().filter(|fact| shown.contains(&fact.ip)) {
        let text = format(fact);
        match annotation(image, fact, &f) {
            Some(note) => writeln!(out, "{:#x}  {text:<48} ; {note}", fact.ip)?,
            None => writeln!(out, "{:#x}  {text}", fact.ip)?,
        }
    }
    Ok(())
}

pub fn src(image: &Image, addr: u64, out: &mut dyn Write) -> Res {
    let f = function(image, addr)?;
    let all = crate::locations::locations(image);
    writeln!(out, "function {:#x}..{:#x}", f.start, f.end)?;
    let mut count = 0;
    for fact in function_facts(image, &f) {
        if let Some(l) = fact.memory.and_then(|memory| crate::source::location_at(&all, memory)) {
            writeln!(out, "{:#x}  {}:{}:{}", fact.ip, l.file, l.line, l.col)?;
            count += 1;
        }
    }
    writeln!(out, "{count} locations")?;
    Ok(())
}
