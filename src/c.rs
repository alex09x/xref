/*
 * xref — Ultra blazing fast cross-references of an x86-64 ELF binary
 * Copyright (c) 2026 Alexander Panasenko
 *
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Pseudo-C decompiler: SSA Def-Use Web locals, frame-normalized stack slots, evidence-backed
//! function signatures, incoming-edge flag propagation, and structured control-flow lifting.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::ops::Range;

use iced_x86::{FlowControl, Mnemonic};

use crate::c_step::{FnCtx, flush_block_end, step};
use crate::calls::leaders_and_stack;
use crate::cfg::{Block, Term};
use crate::expr::{Flags, State};
use crate::image::Image;
use crate::listing::is_call;
use crate::locations::Location;
use crate::runtime::RuntimeMap;
use crate::scan::{branch_target, decode};
use crate::sig::fn_sig;
use crate::ssa_webs::SsaCfg;
use crate::tables::{Table, tables_with_exits};
use crate::type_facts::TypeFacts;

pub const fn find_comment_outside_str(line: &str) -> Option<usize> {
    let bytes = line.as_bytes();
    let (mut in_str, mut escaped, mut i) = (false, false, 0);
    while i < bytes.len() {
        let b = bytes[i];
        if in_str {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_str = false;
            }
        } else if b == b'"' {
            in_str = true;
        } else if b == b'/' && i + 1 < bytes.len() && (bytes[i + 1] == b'*' || bytes[i + 1] == b'/') {
            return Some(i);
        }
        i += 1;
    }
    None
}

pub fn line_idents(line: &str) -> HashSet<String> {
    let mut set = HashSet::new();
    let trim = line.trim_start();
    if trim.starts_with("/*") || trim.starts_with("* ") || trim == "*/" {
        return set;
    }
    let code = find_comment_outside_str(line).map_or(line, |idx| &line[..idx]);
    let mut cur = String::new();
    let (mut in_str, mut escaped) = (false, false);
    for ch in code.chars() {
        if in_str {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_str = false;
            }
            continue;
        }
        if ch == '"' {
            if !cur.is_empty() {
                set.insert(std::mem::take(&mut cur));
            }
            in_str = true;
        } else if ch.is_ascii_alphanumeric() || ch == '_' {
            cur.push(ch);
        } else if !cur.is_empty() {
            set.insert(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        set.insert(cur);
    }
    set
}

/// How many ways lead to each of the `leaders`; `targets` are those that a jump names.
fn count_cfg_preds(
    code: &[u8],
    f: &Range<u64>,
    (leaders, targets): (&BTreeSet<u64>, &BTreeSet<u64>),
    jt: &[Table],
) -> HashMap<u64, usize> {
    let mut preds: HashMap<u64, usize> = HashMap::new();
    let mut ended = false;
    decode(code, f.start, |ins| {
        let fc = ins.flow_control();
        let nx = ins.next_ip();
        // Behind a `ret` or a jump nothing runs into the space in front of the next block.
        let filler = matches!(ins.mnemonic(), Mnemonic::Nop | Mnemonic::Int3) || crate::scan::is_filler(ins);
        ended &= filler && !targets.contains(&ins.ip());
        if ended {
            return;
        }
        ended = matches!(
            fc,
            FlowControl::Return
                | FlowControl::UnconditionalBranch
                | FlowControl::IndirectBranch
                | FlowControl::Interrupt
                | FlowControl::Exception
        );
        if matches!(
            fc,
            FlowControl::Next | FlowControl::Call | FlowControl::IndirectCall | FlowControl::ConditionalBranch
        ) && leaders.contains(&nx)
        {
            *preds.entry(nx).or_insert(0) += 1;
        }
        if fc == FlowControl::ConditionalBranch
            && let Some(bt) = branch_target(ins).filter(|t| f.contains(t))
        {
            *preds.entry(bt).or_insert(0) += 1;
        } else if matches!(fc, FlowControl::UnconditionalBranch | FlowControl::IndirectBranch) {
            if let Some(tbl) = jt.iter().find(|t| t.jumps_at(ins.ip())) {
                for &arm in &tbl.arms {
                    *preds.entry(arm).or_insert(0) += 1;
                }
            } else if !is_call(ins, f)
                && fc != FlowControl::IndirectBranch
                && let Some(bt) = branch_target(ins).filter(|t| f.contains(t))
            {
                *preds.entry(bt).or_insert(0) += 1;
            }
        }
    });
    preds
}

/// A `switch` arm outside of `function` is a tail call: a block that only makes it. It stands behind a
/// block that does not run on, the last one when it can.
fn add_exits(image: &Image, blocks: &mut Vec<Block>, function: &Range<u64>, void: bool) {
    let arms = blocks.iter().filter_map(|block| match &block.term {
        Term::Switch { arms, .. } => Some(arms),
        _ => None,
    });
    let leaves = |arm: &u64| !function.contains(arm) && *arm != crate::tables::NOWHERE;
    let exits: BTreeSet<u64> = arms.flatten().copied().filter(leaves).collect();
    if exits.is_empty() {
        return;
    }
    let count = u64::try_from(exits.len()).unwrap_or(u64::MAX);
    let room = |at: usize| {
        let next = blocks.get(at + 1).map_or(u64::MAX, |next| next.start);
        !matches!(blocks[at].term, Term::Fall | Term::Cond { .. }) && next - blocks[at].start > count
    };
    let Some(at) = (0..blocks.len()).rev().find(|&at| room(at)) else { return };
    // The places behind the function are free, and those between two blocks.
    let first = if at + 1 == blocks.len() { function.end } else { blocks[at].start + 1 };
    let places: Vec<(u64, u64)> = exits.into_iter().zip(first..).collect();
    for block in blocks.iter_mut() {
        let Term::Switch { arms, .. } = &mut block.term else { continue };
        for arm in arms.iter_mut() {
            if let Some((_, place)) = places.iter().find(|(start, _)| start == arm) {
                *arm = *place;
            }
        }
    }
    let made = places.into_iter().map(|(start, place)| {
        // The callee finds its arguments where the code before the `switch` left them.
        let left = image.function_at(start).map(|callee| fn_sig(image, &callee).regs).unwrap_or_default();
        let left: Vec<String> = left.into_iter().map(crate::expr::reg_name).collect();
        let left = if left.is_empty() { String::new() } else { format!("/* {} as they are */", left.join(", ")) };
        let call = format!("{}({left})", crate::names::c_name(image, start));
        let (stmts, text) = if void {
            (vec![format!("{call};")], "return;".to_owned())
        } else {
            (Vec::new(), format!("return {call};"))
        };
        Block { start: place, stmts, term: Term::Return(text) }
    });
    let made: Vec<Block> = made.collect();
    let behind = blocks.split_off(at + 1);
    blocks.extend(made);
    blocks.extend(behind);
}

fn push_in_flags(map: &mut HashMap<u64, (usize, Option<Flags>)>, dst: u64, flags: Option<Flags>) {
    map.entry(dst)
        .and_modify(|(cnt, cur)| {
            *cnt += 1;
            if *cur != flags {
                *cur = None;
            }
        })
        .or_insert((1, flags));
}

type CRes = Result<(u64, String), String>;

#[derive(Clone, Default)]
pub struct COptions {
    pub from: Option<u64>,
    pub to: Option<u64>,
    pub mark_ip: Option<u64>,
    pub mark_targets: Option<HashMap<u64, crate::slice_parse::MarkKind>>,
    pub keep_gotos: bool,
    pub only_paths_to: Option<u64>,
    /// Variables and the classes the reader states for them (`crate::pascal::stated`).
    pub types: Vec<(String, String)>,
}

pub fn c_one(img: &Image, locs: &[Location], rt: &RuntimeMap, addr: u64, from: Option<u64>, to: Option<u64>) -> CRes {
    c_one_marked(img, locs, rt, addr, from, to, None)
}

pub fn c_one_marked(
    img: &Image,
    locs: &[Location],
    rt: &RuntimeMap,
    addr: u64,
    from: Option<u64>,
    to: Option<u64>,
    mark_ip: Option<u64>,
) -> CRes {
    c_one_options(img, locs, rt, addr, COptions { from, to, mark_ip, ..Default::default() })
}

#[allow(clippy::too_many_lines)] // Lifting loop plus the optional only-paths pruning pass; split separately.
pub fn c_one_options(img: &Image, locs: &[Location], rt: &RuntimeMap, addr: u64, options: COptions) -> CRes {
    let COptions { from, to, mark_ip, mark_targets, keep_gotos, only_paths_to, types } = options;
    // Blocks are pruned whole, so the target's own block may continue past ADDR; mark ADDR's
    // statement so the reader sees where the requested instruction is.
    let mark_ip = mark_ip.or(only_paths_to);
    let (f, code) = img
        .function_or_span(addr, to)
        .and_then(|f| Some((f.clone(), img.code(&f)?)))
        .ok_or_else(|| format!("no function contains {addr:#x}"))?;
    let (shown, sig, found_tables) =
        (from.unwrap_or(f.start)..to.unwrap_or(f.end), fn_sig(img, &f), tables_with_exits(img, &f));
    let ssa = SsaCfg::analyze(img, rt, &f, &sig, &found_tables);
    if let Some(target) = only_paths_to {
        crate::only_paths::validate_target(target, &f, &ssa.ip_to_idx)?;
    }
    let tf = TypeFacts::build(img, locs, rt, &f, &sig, &ssa);
    let (leaders, targets, _) = leaders_and_stack(code, &f, &found_tables);
    let mut pred_counts = count_cfg_preds(code, &f, (&leaders, &targets), &found_tables);
    let mut in_flags: HashMap<u64, (usize, Option<Flags>)> = HashMap::new();
    let partial_slice = from.is_some() || to.is_some();
    let float_abi = !sig.float_params.is_empty() || matches!(tf.ret_kind, crate::type_facts::ReturnKind::Float(_));
    let ret_reads = u16::from(matches!(tf.ret_kind, crate::type_facts::ReturnKind::Float(_)) || tf.xmm0_note.is_some());
    // Any function that writes an xmm register may read it in a later block (#430).
    let returned = ssa.call_floats.values().any(|call| call.result.is_some());
    let xmm_live = (float_abi || returned || crate::xmm_live::writes_xmm(&ssa.insns)).then(|| {
        let mut live = crate::xmm_live::XmmLive::build(
            img,
            &f,
            code,
            &found_tables,
            ret_reads,
            &sig.float_params,
            &ssa.call_floats,
        );
        live.show_unread = !float_abi;
        live
    });
    let dispatches = crate::vtables::dispatches(img, f.start);
    let chrono = crate::chrono_ms::Chrono::new(&ssa.insns);
    let ctx = FnCtx {
        image: img,
        locations: locs,
        runtime: rt,
        tables: &found_tables,
        function: &f,
        ssa: &ssa,
        ret_kind: tf.ret_kind,
        partial_slice,
        mark_ip,
        mark_targets: mark_targets.as_ref(),
        xmm0_note: tf.xmm0_note,
        xmm_live: xmm_live.as_ref(),
        dispatches: &dispatches,
        singles: sig.float_params.iter().filter(|p| p.ty == crate::sig::xmm::F32).map(|p| p.name()).collect(),
        chrono: &chrono,
        types: {
            let mut types = tf.declared(&ssa);
            for (target, bits) in crate::result_bits::of_callees(img, &ssa) {
                // Its own listing says whether a result of 64 bits has a sign.
                let ty =
                    ["u8", "u16", "u32", ""][usize::from(bits > 8) + usize::from(bits > 16) + usize::from(bits > 32)];
                types.returns(rt.callee(img, target), ty, bits);
            }
            types
        },
        slot_calls: crate::pascal::classes(img)
            .map(|_| crate::pascal::receiver::receivers(ssa.insns.iter(), &targets))
            .unwrap_or_default(),
        receivers: std::cell::RefCell::default(),
    };
    // A float parameter register reads as its `arg_fN` variable: unwritten at the entry, and every
    // block end of a float-ABI function assigns live xmm values back to it (`XmmLive::flush`).
    let homes: Vec<_> = sig.float_params.iter().map(|p| (p.reg(), p.name())).collect();
    let numbers = std::rc::Rc::new(ctx.types.numbers());
    let mut state = State {
        in_prologue: from.is_none(),
        numbers: std::rc::Rc::clone(&numbers),
        uses_fp: sig.uses_fp,
        stack_arg_first: crate::abi::stack_arg_first(&sig.regs),
        stack: ssa.stack.spill_to_arg.clone(),
        x87: ssa.fpu.as_ref().map(|stack| stack.at_entry(shown.start)).unwrap_or_default(),
        homes: homes.clone(),
        ..State::default()
    };
    let mut blocks: Vec<Block> = Vec::new();
    let mut exits = crate::joined_flags::Exits::default();
    let mut cur = Block { start: shown.start, stmts: Vec::new(), term: Term::Fall };
    let (mut prev_ip, mut after_call) = (None, false);
    let mut decoded = Vec::new();
    decode(code, f.start, |instruction| decoded.push(*instruction));
    // A frame pointer set from rsp after the allocation reads as rsp (#338).
    crate::frame_alias::canonical(&mut decoded);
    crate::i386::pic::canonical(img, &mut decoded, &found_tables);
    for instruction in &decoded {
        let ip = instruction.ip();
        if leaders.contains(&ip) {
            let keep_fall = !targets.contains(&ip) && matches!(cur.term, Term::Cond { .. });
            // A call that does not return leads nowhere.
            if after_call && matches!(cur.term, Term::Return(_)) {
                pred_counts.entry(ip).and_modify(|ways| *ways = ways.saturating_sub(1));
            }
            if shown.contains(&ip) {
                // Before the flags flow on: carrying xmm values may rename what they read.
                flush_block_end(&ctx, &mut state, prev_ip, &mut cur.stmts);
            }
            if (!cur.stmts.is_empty() || cur.term != Term::Fall) && matches!(cur.term, Term::Fall | Term::Cond { .. }) {
                push_in_flags(&mut in_flags, ip, state.flags.clone());
            }
            // Nothing leads to what fills the space between two blocks.
            let runs = cur.start == f.start || pred_counts.contains_key(&cur.start);
            if runs && cur.start != ip && matches!(cur.term, Term::Fall | Term::Cond { .. }) {
                exits.add(cur.start, ip, state.flags.as_ref());
            }
            if shown.contains(&ip) {
                let prev = std::mem::replace(&mut cur, Block { start: ip, stmts: Vec::new(), term: Term::Fall });
                if !prev.stmts.is_empty() || prev.term != Term::Fall || !blocks.is_empty() {
                    blocks.push(prev);
                }
            }
            let mut old = std::mem::take(&mut state);
            let merged_flags = in_flags
                .get(&ip)
                .filter(|(seen, _)| pred_counts.get(&ip).is_some_and(|&tot| *seen == tot))
                .and_then(|(_, fl)| fl.clone())
                .or_else(|| Some(Flags { op: crate::cond::FlagOp::Joined(ip), ..Flags::default() }));
            let base = State {
                numbers: std::rc::Rc::clone(&numbers),
                const_saved: std::mem::take(&mut old.const_saved),
                fn_saved: std::mem::take(&mut old.fn_saved),
                stack: ssa.stack.spill_to_arg.clone(),
                uses_fp: sig.uses_fp,
                stack_arg_first: crate::abi::stack_arg_first(&sig.regs),
                flags: merged_flags,
                waiting: ssa.stack.passed.at_entry(ip, &|place, number, start| {
                    let at = place - ssa.stack.frame_sp;
                    let start = start.map(|start| start - ssa.stack.frame_sp);
                    let Some(ty) = number else { return crate::stack_numbers::name_at(&ssa.stack, at, start) };
                    if let Some(part) = crate::stack_numbers::number_inside(&ssa.stack, at, ty) {
                        return part;
                    }
                    let name = crate::expr::stack_name(at);
                    let own = ctx.types.declared_type(&name) == Some(ty);
                    if own { name } else { crate::stack_numbers::part_of(&name, 0, ty) }
                }),
                x87: ssa.fpu.as_ref().map(|stack| stack.at_entry(ip)).unwrap_or_default(),
                homes: homes.clone(),
                ..State::default()
            };
            state = if keep_fall { State { flags: old.flags, rodata_ptrs: old.rodata_ptrs, ..base } } else { base };
        } else if instruction.flow_control() != FlowControl::Exception
            && let Term::Return(s) = std::mem::replace(&mut cur.term, Term::Fall)
            && !s.is_empty()
        {
            cur.stmts.push(s);
        }
        if shown.contains(&ip)
            && let Some(&ins_idx) = ssa.ip_to_idx.get(&ip)
        {
            let prev_len = cur.stmts.len();
            step(&ctx, &mut state, instruction, ins_idx, &mut cur);
            if let Some(live) = ctx.xmm_live {
                live.bind_unlifted_writes(&mut state, ip);
            }
            if let Some(kind) = ctx.mark_kind(instruction) {
                let suffix = match kind {
                    crate::slice_parse::MarkKind::Exact => " /* @xref_slice_target */",
                    crate::slice_parse::MarkKind::MayAlias => " /* @xref_slice_target */ /* may-alias */",
                };
                if cur.stmts.len() > prev_len {
                    if let Some(last) = cur.stmts.last_mut() {
                        last.push_str(suffix);
                    }
                } else if let Term::Return(ref mut s) = cur.term
                    && !s.is_empty()
                {
                    s.push_str(suffix);
                } else if only_paths_to == Some(instruction.ip()) {
                    // The target produced no pseudo-C of its own (e.g. `nop`, a compare): emit the
                    // marker as its own line so --only-paths-to always shows where ADDR is.
                    cur.stmts.push(format!("/* @xref_slice_target {:#x} */", instruction.ip()));
                }
            }
            if let Term::Cond { target, .. } | Term::Jump(target) = cur.term {
                push_in_flags(&mut in_flags, target, state.flags.clone());
                exits.add(cur.start, target, state.flags.as_ref());
            }
            if let Term::Switch { arms, .. } = &cur.term {
                for &arm in arms {
                    exits.add(cur.start, arm, state.flags.as_ref());
                }
            }
        }
        prev_ip = Some(ip);
        after_call = matches!(instruction.flow_control(), FlowControl::Call | FlowControl::IndirectCall);
    }
    flush_block_end(&ctx, &mut state, prev_ip, &mut cur.stmts);
    blocks.push(cur);
    exits.name(&mut blocks, &pred_counts);
    add_exits(img, &mut blocks, &f, tf.ret_kind.is_void());
    let blocks = if let Some(target) = only_paths_to {
        crate::only_paths::prune_to_only_paths(blocks, &f, target)?
    } else {
        blocks
    };
    let mut blocks = blocks;
    if !partial_slice {
        let last = |at: u64| {
            decoded[..decoded.partition_point(|ins| ins.ip() < at)].last().map_or(at, iced_x86::Instruction::ip)
        };
        let asked = |start: u64, end: u64| {
            let marks = mark_targets.iter().flat_map(HashMap::keys).chain(mark_ip.as_ref());
            marks.into_iter().any(|ip| (start..end).contains(ip))
        };
        crate::const_tests::fold(&mut blocks, &last, f.end, &asked);
    }
    let fold_floats = (float_abi || ssa.fpu.is_some()) && !partial_slice && only_paths_to.is_none();
    let x87_parameters = ssa.fpu.as_ref().map(|stack| stack.parameters);
    let text = body::finish_c_body(&ssa, &tf, (&f, &shown), blocks, keep_gotos, (&homes, fold_floats, x87_parameters));
    // A parity test before an ordered float comparison adds nothing in C.
    let text = crate::float_alu::truth::simplify(&crate::float_alu::guards::simplify(&text));
    // A multiply by a magic number and shifts that divide by a constant.
    let number = |name: &str, signed, bits| {
        // C divides no pointer.
        let number = ctx.types.as_number(name, signed, bits);
        let pointer = number == name && ctx.types.declared_type(name).is_some_and(|ty| ty.ends_with('*'));
        if pointer { format!("(usize){name}") } else { number }
    };
    let bits = |name: &str| {
        let float = name.starts_with("fp_")
            || name.starts_with("x87_")
            || ctx.types.declared_type(name).is_some_and(|ty| ty.starts_with('f'));
        if float { 0 } else { ctx.types.bound(name) }
    };
    let negative = |name: &str| ctx.types.is_negative(name);
    let cast = |text: &str, part, after: &str| ctx.types.cast_for(text, part, after);
    let dividends = crate::divide::Variables { number: &number, bits: &bits, negative: &negative, cast: &cast };
    let text = crate::divide::simplify(&text, &dividends);
    let text = casts::drop_redundant(&text);
    // A Free Pascal method names its object's fields and the classes it refers to.
    let text = crate::pascal::c_names::rewrite(img, f.start, text, &types, &ctx.receivers.take());
    // A load or store at a global variable's address reads as its name (#409).
    let stated = crate::pascal::record_globals::stated(img, &types);
    Ok((f.start, crate::globals_c::rewrite(img, &text, &stated)))
}

mod arg_objects;
mod body;
mod casts;
#[cfg(test)]
mod sum_tests;
#[cfg(test)]
mod tests;
