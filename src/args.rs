/*
 * xref — Ultra blazing fast cross-references of an x86-64 ELF binary
 * Copyright (c) 2026 Alexander Panasenko
 *
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Call-site constant and symbolic argument recovery (`args`) for System V AMD64 register and stack slots.

use std::collections::{BTreeSet, HashSet};
use std::io::Write;
use std::ops::Range;

use iced_x86::{FlowControl, OpKind};
use rayon::prelude::*;

use crate::commands::Res;
use crate::graph::{call_target, resolve_addr};
use crate::image::Image;
use crate::listing::goes_out;
use crate::locations::{Location, locations};
use crate::scan::{branch_target, decode};

mod i386;
mod preflight;
mod resolve;
#[cfg(test)]
mod tests;
mod tracker;

#[allow(unused_imports)]
pub use preflight::{
    CallSitePreflight, CompareOp, Preflight, SiteStatus, SiteVerdict, ValueFilter, filter_preflight,
    filter_preflight_by,
};
#[allow(unused_imports)]
pub use resolve::{ResolvedArg, resolve_arg_in_block};
pub use tracker::Tracker;

pub fn analyze_caller(
    image: &Image,
    locs: &[Location],
    f: &Range<u64>,
    bytes: &[u8],
    target: u64,
    max_stack: usize,
) -> Vec<(u64, Range<u64>, Vec<String>)> {
    analyze_caller_by(image, locs, f, bytes, &|instruction| call_target(image, instruction) == Some(target), max_stack)
}

/// The call sites in `f` of the calls `reaches` accepts, each with its arguments.
pub fn analyze_caller_by(
    image: &Image,
    locs: &[Location],
    f: &Range<u64>,
    bytes: &[u8],
    reaches: &(dyn Fn(&iced_x86::Instruction) -> bool + Sync),
    max_stack: usize,
) -> Vec<(u64, Range<u64>, Vec<String>)> {
    let mut has_call = false;
    let mut leaders = BTreeSet::new();
    decode(bytes, f.start, |instruction| {
        if goes_out(instruction, f) && reaches(instruction) {
            has_call = true;
        }
        if let Some(dest) = branch_target(instruction)
            && f.contains(&dest)
        {
            leaders.insert(dest);
        }
    });
    if !has_call {
        return Vec::new();
    }

    let mut all_insns = Vec::new();
    decode(bytes, f.start, |ins| all_insns.push(*ins));

    let mut tracker = Tracker::of(&all_insns);
    let mut sites = Vec::new();
    let mut block_start_idx = 0;
    let mut prior_writes = HashSet::new();

    for (idx, ins) in all_insns.iter().enumerate() {
        if leaders.contains(&ins.ip()) {
            tracker.pushed.clear();
            block_start_idx = idx;
        }

        if goes_out(ins, f) && reaches(ins) {
            let block_insns = &all_insns[block_start_idx..idx];
            let mut snapshot = tracker.snapshot(max_stack);
            preflight::enhance_snapshot_with_block_resolutions(image, locs, block_insns, &prior_writes, &mut snapshot);
            if crate::abi::current() == crate::abi::Abi::I386 {
                // What follows a jump is no code the callee returns to.
                let after = all_insns.get(idx + 1).filter(|_| ins.flow_control() != FlowControl::ConditionalBranch);
                i386::trim(image, ins, after, &mut snapshot);
            }
            sites.push((ins.ip(), f.clone(), snapshot));
        }

        if matches!(ins.flow_control(), FlowControl::Call | FlowControl::IndirectCall) {
            for r in tracker::VOLATILE {
                tracker.regs.remove(&r);
                // A call clobbers volatile registers: they no longer hold the caller's incoming arguments.
                prior_writes.insert(r);
            }
            tracker.pushed.clear();
            block_start_idx = idx.saturating_add(1);
            continue;
        }

        if matches!(
            ins.flow_control(),
            FlowControl::UnconditionalBranch
                | FlowControl::ConditionalBranch
                | FlowControl::IndirectBranch
                | FlowControl::Return
                | FlowControl::Interrupt
        ) {
            block_start_idx = idx.saturating_add(1);
        }

        if ins.op0_kind() == OpKind::Register {
            prior_writes.insert(ins.op0_register().full_register());
        }

        tracker.step(image, locs, ins, max_stack);
    }

    sites
}

pub fn args(image: &Image, spec: &str, max_stack: usize, filter: Option<&str>, out: &mut dyn Write) -> Res {
    // A function the binary imports (`memcpy`, its GOT slot or PLT stub): its calls through either.
    if let Some(import) = crate::graph::import_named(image, spec) {
        return match filter {
            Some(expr) => {
                let shown = import.stubs.first().or_else(|| import.slots.first()).copied().unwrap_or_default();
                filter_preflight_by(image, shown, expr, &|instruction| {
                    // The stubs' own jumps through the slot are not calls of the program.
                    import.matches(instruction)
                        && !import.stubs.iter().any(|stub| (*stub..stub + 16).contains(&instruction.ip()))
                })?
                .print(out)?;
                Ok(())
            }
            None => import_args(image, &import, max_stack, out),
        };
    }
    let raw = resolve_addr(image, spec)?;
    let target = image.function_at(raw).map_or(raw, |f| f.start);

    if let Some(filter_expr) = filter {
        let report = filter_preflight(image, target, filter_expr)?;
        report.print(out)?;
        return Ok(());
    }

    let all_locs = locations(image);
    let mut sites: Vec<(u64, Range<u64>, Vec<String>)> = image
        .functions
        .par_iter()
        .filter_map(|f| Some((f, image.code(f)?)))
        .flat_map_iter(|(f, bytes)| analyze_caller(image, &all_locs, f, bytes, target, max_stack))
        .collect();
    sites.sort_by_key(|(ip, ..)| *ip);
    for (ip, f, items) in &sites {
        let joined = items.join("  ");
        let (start, end) = (f.start, f.end);
        writeln!(out, "{ip:#x}  in {start:#x}..{end:#x}  {joined}")?;
    }
    writeln!(out, "{} call sites", sites.len())?;
    Ok(())
}

/// The call sites of an import and the arguments each passes.
fn import_args(image: &Image, import: &crate::graph::ImportTargets, max_stack: usize, out: &mut dyn Write) -> Res {
    let all_locs = locations(image);
    let reaches = |instruction: &iced_x86::Instruction| import.matches(instruction);
    let mut sites: Vec<(u64, Range<u64>, Vec<String>)> = image
        .functions
        .par_iter()
        .filter(|f| !import.stubs.iter().any(|stub| f.contains(stub)))
        .filter_map(|f| Some((f, image.code(f)?)))
        .flat_map_iter(|(f, bytes)| analyze_caller_by(image, &all_locs, f, bytes, &reaches, max_stack))
        .collect();
    sites.sort_by_key(|(ip, ..)| *ip);
    let stubs: Vec<String> = import.stubs.iter().map(|stub| format!("{stub:#x}")).collect();
    let slots: Vec<String> = import.slots.iter().map(|slot| format!("{slot:#x}")).collect();
    writeln!(
        out,
        "import {}: PLT {}; GOT slot {}",
        import.name,
        if stubs.is_empty() { "none".to_owned() } else { stubs.join(", ") },
        slots.join(", ")
    )?;
    for (ip, f, items) in &sites {
        writeln!(out, "{ip:#x}  in {:#x}..{:#x}  {}", f.start, f.end, items.join("  "))?;
    }
    writeln!(out, "{} call sites", sites.len())?;
    Ok(())
}
