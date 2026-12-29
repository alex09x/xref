/*
 * XRef — the arguments that x86-64 code stores on the stack for a call (#494)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! The stack arguments of a call in x86-64 code that does not push them: `mov [rsp+0x20], 2` in front
//! of the call. Windows x64 passes every argument after the fourth this way, System V records by value
//! and what follows the sixth. A value that cannot have changed since stands in the call, else the slot.

use std::collections::BTreeMap;

use iced_x86::{FlowControl, Instruction, Mnemonic, OpKind, Register};

use crate::c_step::FnCtx;
use crate::expr::{State, reg_name, stack_name};

/// How many stack arguments of an unknown number are looked for.
const MOST: usize = 64;

/// How many bytes `fstp tbyte ptr` stores: a `long double` argument, which has two places.
const LONG: i64 = 10;

/// What the block has stored at a place of the frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stored {
    /// A name or a constant that still has the value.
    value: Option<String>,
    /// No call has come after the store.
    fresh: bool,
    /// How many bytes were stored.
    size: i64,
}

/// The stores of a block, by their distance from `rsp` at the entry of the function.
pub type Stores = BTreeMap<i64, Stored>;

/// Whether `text` is a constant, a name or the address of one.
pub fn is_simple(text: &str) -> bool {
    let name = text.strip_prefix('&').unwrap_or(text);
    let quoted =
        text.len() > 1 && text.starts_with('"') && text.ends_with('"') && !text[1..text.len() - 1].contains('"');
    let register = name.starts_with("zmm") || name.starts_with("xmm");
    let number = name.strip_prefix('-').unwrap_or(name);
    quoted || (!register && !number.is_empty() && number.chars().all(|c| c.is_alphanumeric() || "_.$:".contains(c)))
}

/// The place of the operand that `ins` stores to, from `rsp` at the entry.
fn place(ctx: &FnCtx<'_>, state: &State, ins: &Instruction) -> Option<i64> {
    let norm = ctx.ssa.stack.norm_by_ip.get(&ins.ip());
    norm.map(|norm| norm + ctx.ssa.stack.frame_sp).or_else(|| state.cur_arg.map(crate::stack_args::Place::offset))
}

/// The two halves of a 16-byte value.
fn halves(ctx: &FnCtx<'_>, state: &State, text: &str) -> Option<[Option<String>; 2]> {
    if text == "0" {
        return Some([Some("0".to_owned()), Some("0".to_owned())]);
    }
    if let Some(index) = text.strip_prefix("*(u128 *)&arg_").and_then(|index| index.parse::<usize>().ok()) {
        return Some([Some(format!("arg_{index}")), Some(format!("arg_{}", index + 1))]);
    }
    let slot = |text: &str| i64::from_str_radix(text.strip_prefix("slot_")?, 16).ok();
    let half = |norm: i64| {
        let kept = state.stores.get(&(norm + ctx.ssa.stack.frame_sp)).and_then(|stored| stored.value.clone());
        kept.or_else(|| ctx.ssa.stack.slots.contains_key(&norm).then(|| stack_name(norm)))
    };
    if text.starts_with("((u128)") {
        let halves = crate::wide_slots::halves(text, &crate::expr::num);
        return Some(halves.map(|text| slot(&text).map_or_else(|| is_simple(&text).then(|| text.clone()), half)));
    }
    let at = slot(text)?;
    Some([half(at), half(at + 8)])
}

fn size(ins: &Instruction) -> i64 {
    i64::try_from(ins.memory_size().size()).unwrap_or(0).max(1)
}

/// Forgets what the memory operand of `ins` replaces, whatever the instruction puts there.
pub fn overwrite(ctx: &FnCtx<'_>, state: &mut State, ins: &Instruction) {
    let reads = matches!(ins.mnemonic(), Mnemonic::Cmp | Mnemonic::Test | Mnemonic::Push | Mnemonic::Bt);
    if crate::abi::ptr() == 8
        && !state.waiting.is_empty()
        && ins.op0_kind() == OpKind::Memory
        && !reads
        && let Some(at) = place(ctx, state, ins)
    {
        let (end, before) = (at + size(ins), state.waiting.len());
        // The upper half of a pushed constant comes after it (`crate::stack_numbers::patch_pushed`).
        let constant = |text: &String| crate::carry_cond::parse_const_u64(text, 64).is_some();
        let patches = size(ins) == 4
            && at % 8 != 0
            && crate::scan::immediates(ins).next().is_some()
            && state.waiting.get(&(at - 4)).is_some_and(constant);
        if !patches {
            state.waiting.retain(|&pushed, _| pushed + 8 <= at || pushed >= end);
        }
        // `push rsi; push rsi; fstp tbyte ptr [rsp]`: the pushes only make room.
        if state.waiting.len() < before {
            state.pushed.clear();
        }
    }
    if state.stores.is_empty() || ins.op0_kind() != OpKind::Memory || reads {
        return;
    }
    let (stack, ptr) = (&ctx.ssa.stack, crate::abi::ptr());
    let Some(at) = place(ctx, state, ins) else {
        // A store through a pointer can reach a local whose address is known somewhere.
        if !ins.is_ip_rel_memory_operand() && stack.slots.values().any(|slot| slot.addr_taken) {
            state.stores.values_mut().for_each(|stored| stored.value = None);
        }
        return;
    };
    // What stood there is gone, and so is each copy that is known by the name of the place.
    let end = at + size(ins);
    // A part of a value leaves the rest of it.
    let part = |place: i64, stored: &Stored| place == at && stored.size > end - at;
    state.stores.retain(|&place, stored| place < at || place >= end || part(place, stored));
    for (_, stored) in state.stores.range_mut(at - ptr + 1..=at) {
        stored.value = None;
    }
    if let Some(argument) = state.cur_arg.map(|place| state.stack_arg(place)) {
        assigned(state, &argument);
    } else {
        for place in at - ptr + 1..end {
            assigned(state, &stack_name(place - stack.frame_sp));
        }
    }
}

/// Before `ins` changes a variable that stands in an argument on the stack: the argument gets the old value.
pub fn keep_passed(ctx: &FnCtx<'_>, state: &mut State, ins: &Instruction, ins_idx: usize, lines: &mut Vec<String>) {
    if state.passed().next().is_none() || ins.flow_control() != FlowControl::Next {
        return;
    }
    let meta = &ctx.ssa.metas[ins_idx];
    for web in [meta.def_web, meta.rdx_def_web].into_iter().flatten() {
        let name = &ctx.ssa.webs[web].name;
        if state.passed().any(|text| crate::idents::has_ident(text, name)) {
            // `mul` sets two registers.
            let second = if meta.rdx_def_web == Some(web) { "_1" } else { "" };
            let old = format!("old_{:x}{second}", ins.ip());
            let unit = if crate::abi::ptr() == 4 { "u32" } else { "u64" };
            let ty = ctx.types.declared_type(name).unwrap_or(unit);
            let space = if ty.ends_with('*') { "" } else { " " };
            lines.push(format!("{ty}{space}{old} = {name};"));
            state.passed().for_each(|text| *text = crate::idents::replace_ident(text, name, &old));
        }
    }
}

/// GCC loads another value into the register of an index before it jumps: when `lines` since `from`, those of `ins`,
/// change a variable in the index of the `switch`, that gets the old value.
pub fn keep_index(ctx: &FnCtx<'_>, state: &mut State, ins_idx: usize, (from, lines): (usize, &mut Vec<String>)) {
    let Some(index) = state.switch_idx.as_mut() else { return };
    if let Some(web) = ctx.ssa.metas[ins_idx].def_web {
        let name = &ctx.ssa.webs[web].name;
        let changes = |line: &String| line.starts_with(&format!("{name} = "));
        if crate::idents::has_ident(index, name) && lines.iter().skip(from).any(changes) {
            let old = format!("old_{:x}", ctx.ssa.insns[ins_idx].ip());
            let unit = if crate::abi::ptr() == 4 { "u32" } else { "u64" };
            let ty = ctx.types.declared_type(name).filter(|ty| !ty.ends_with('*')).unwrap_or(unit);
            lines.insert(from, format!("{ty} {old} = {name};"));
            *index = crate::idents::replace_ident(index, name, &old);
        }
    }
}

/// Notes that `ins` stores the value `text`.
pub fn store(ctx: &FnCtx<'_>, state: &mut State, ins: &Instruction, text: &str) {
    let Some(at) = place(ctx, state, ins) else { return };
    let (ptr, size) = (crate::abi::ptr(), size(ins));
    let halves = if size == 2 * ptr { halves(ctx, state, text) } else { None };
    let (low, high) = match halves {
        Some([low, high]) => (low, Some(high)),
        None => (((size <= ptr || size == LONG) && is_simple(text)).then(|| text.to_owned()), None),
    };
    let half = if high.is_some() { ptr } else { size };
    // What is left of a longer value there keeps its length.
    let (value, kept) = state.stores.get(&at).map_or((low, half), |whole| (None, whole.size));
    state.stores.insert(at, Stored { value, fresh: true, size: kept });
    if let Some(value) = high {
        state.stores.insert(at + ptr, Stored { value, fresh: true, size: ptr });
    }
}

/// Forgets the values that are known by the name of a variable that gets a new value.
pub fn assigned(state: &mut State, name: &str) {
    for stored in state.stores.values_mut().filter(|stored| stored.value.as_deref() == Some(name)) {
        stored.value = None;
    }
}

/// The registers of `regs` that hold arguments of a call: not the last ones when the code has put nothing
/// into them. A callee with a variable number of arguments saves them all.
pub fn registers<'a>(state: &State, regs: &'a [Register]) -> &'a [Register] {
    let empty = |reg: &&Register| state.regs.get(&reg.full_register()).is_none_or(|text| *text == reg_name(**reg));
    &regs[..regs.len() - regs.iter().rev().take_while(empty).count()]
}

/// The stack arguments of the call `ins` behind those that the code has pushed for it. It has its other
/// arguments in `filled` of the registers `regs`.
pub fn args(ctx: &FnCtx<'_>, state: &State, ins: &Instruction, (filled, regs): (usize, usize)) -> Vec<String> {
    let (stack, ptr) = (&ctx.ssa.stack, crate::abi::ptr());
    let calls = matches!(ins.flow_control(), FlowControl::Call | FlowControl::IndirectCall);
    let Some(&sp) = stack.sp_at_call.get(&ins.ip()) else { return Vec::new() };
    // A 32-bit call takes what was pushed or stored in front of it (`crate::calls`).
    if calls && ptr == 4 {
        return Vec::new();
    }
    // At a jump to another function the return address is on the stack already.
    let first = sp + i64::try_from(crate::abi::shadow()).unwrap_or(0) + if calls { 0 } else { ptr };
    let at = |index: usize| first + ptr * i64::try_from(index).unwrap_or(0);
    let slot = |place: i64| stack.slots.get(&(place - stack.frame_sp));
    let named = |place: i64| {
        if let Some(pushed) = state.waiting.get(&place) {
            return pushed.clone();
        }
        let kept = state.stores.get(&place).and_then(|stored| stored.value.clone());
        // At a jump the arguments of the function itself stand there.
        let own = || {
            let index = usize::try_from((place - first) / ptr).ok().filter(|_| !calls && slot(place).is_none())?;
            Some(format!("arg_{}", state.stack_arg_first + index))
        };
        kept.or_else(own).unwrap_or_else(|| stack_name(place - stack.frame_sp))
    };
    // The code stores them for the call and never reads them.
    let stored = |place: &i64| {
        state.stores.get(place).is_some_and(|stored| stored.fresh)
            && slot(*place).is_some_and(|slot| slot.reads == 0 && !slot.addr_taken)
    };
    // A pushed value stands in the call already.
    let pushed = if calls && ptr == 8 { state.pushed.len() } else { 0 };
    if let Some(callee) = crate::call_regs::code_of(ctx.image, ins) {
        let mut args = Vec::new();
        let sig = crate::sig::fn_sig(ctx.image, &callee).stack;
        for index in sig.indexes() {
            let place = at(index);
            // How far a record or a variable number of arguments goes shows in what the code has stored.
            if sig.taken.contains(&index) {
                if filled == regs {
                    let first = index.max(pushed);
                    args.extend((first..first + MOST).map(at).take_while(stored).map(named));
                }
                break;
            }
            if index < pushed {
                continue;
            }
            // A jump that has replaced a part of the function's own argument passes that argument on.
            let part = state.stores.get(&place).is_some_and(|stored| stored.size < sig.size(index));
            let own = !calls && part && crate::sig::fn_sig(ctx.image, ctx.function).stack.types.contains_key(&index);
            // Two pushes of one number.
            let ty = sig.types.get(&index).copied().unwrap_or_default();
            let parts = (index..index + crate::stack_args::places(ty)).map_while(|index| state.waiting.get(&at(index)));
            let parts: Vec<String> = parts.cloned().collect();
            if let Some(number) = crate::stack_numbers::joined(ty, &parts, &state.numbers).filter(|_| parts.len() > 1) {
                args.push(number);
                continue;
            }
            let stored = state.stores.contains_key(&place) || state.waiting.contains_key(&place);
            if !own && (stored || slot(place).is_some_and(|slot| slot.writes > 0)) {
                args.push(named(place));
            } else if !calls {
                // The function's own argument is still there.
                args.push(format!("arg_{}", state.stack_arg_first + index));
            } else {
                break;
            }
        }
        return args;
    }
    // Nothing tells how many arguments an unknown callee takes. The registers come first, but a `long double`
    // never stands in one.
    let long = |place: i64| state.stores.get(&place).is_some_and(|stored| stored.size == LONG);
    if ptr == 4 || filled < crate::abi::current().register_args() && !long(first) {
        return Vec::new();
    }
    let next = |&index: &usize| Some(index + if long(at(index)) { 2 } else { 1 });
    std::iter::successors(Some(pushed), next).take(MOST).map(at).take_while(stored).map(named).collect()
}

/// Leaves only the values that code in front of the 64-bit call `ins` has pushed for it. `push rax` in the
/// middle of a function aligns the stack (#536).
pub fn keep_pushed(ctx: &FnCtx<'_>, state: &mut State, ins: &Instruction) {
    if crate::abi::ptr() == 4 || state.pushed.is_empty() {
        return;
    }
    if let Some(callee) = crate::call_regs::code_of(ctx.image, ins) {
        let stack = crate::sig::fn_sig(ctx.image, &callee).stack;
        if stack.taken.is_empty() {
            let count = stack.count();
            state.pushed.drain(..state.pushed.len().saturating_sub(count));
            return;
        }
    }
    // How far a record or a variable number of arguments goes shows in what the code has pushed. A register
    // that holds nothing is no part of it.
    let nothing = |text: &String| {
        crate::expr::CALLEE_SAVED.iter().chain(&crate::abi::VOLATILE).any(|reg| reg_name(*reg) == *text)
    };
    let aligns = state.pushed.iter().take_while(|text| nothing(text)).count();
    state.pushed.drain(..aligns);
}

/// After a call the places that it had its arguments in belong to the callee, and an address that has
/// left the function can have been written through.
pub fn called(ctx: &FnCtx<'_>, state: &mut State, ins: &Instruction, args: usize) {
    if crate::abi::ptr() == 8 && !state.waiting.is_empty() {
        let sp = ctx.ssa.stack.sp_at_call.get(&ins.ip()).copied().unwrap_or(i64::MAX);
        let taken = crate::call_regs::code_of(ctx.image, ins).map(|callee| crate::sig::fn_sig(ctx.image, &callee));
        let taken = taken.map_or(0, |sig| sig.stack.count()).max(args);
        let shadow = i64::try_from(crate::abi::shadow()).unwrap_or(0);
        let behind = sp.saturating_add(shadow + 8 * i64::try_from(taken).unwrap_or(0));
        state.waiting.retain(|&at, _| at >= behind);
    }
    if state.stores.is_empty() {
        return;
    }
    let stack = &ctx.ssa.stack;
    let taken = |norm: i64| stack.slots.get(&norm).is_some_and(|slot| slot.addr_taken);
    let any_taken = stack.slots.values().any(|slot| slot.addr_taken);
    let sp = stack.sp_at_call.get(&ins.ip()).copied().unwrap_or(i64::MAX);
    let behind = sp.saturating_add(
        i64::try_from(crate::abi::shadow()).unwrap_or(0) + crate::abi::ptr() * i64::try_from(args).unwrap_or(0),
    );
    state.stores.retain(|&place, _| place >= behind && !taken(place - stack.frame_sp));
    for stored in state.stores.values_mut() {
        stored.fresh = false;
        stored.value = stored.value.take().filter(|value| !(any_taken && value.starts_with("slot_")));
    }
}

#[cfg(test)]
mod tests {
    use super::is_simple;

    #[test]
    fn a_value_that_stands_in_the_call_is_a_name_or_a_constant() {
        for simple in ["7", "-1", "0x4000", "arg_0", "v_12", "&slot_18", "\"text\"", "TITEMS.TOTAL", "game::step"] {
            assert!(is_simple(simple), "{simple}");
        }
        for other in ["v_1 + 3", "(u8)v_1", "*(u64 *)(arg_0)", "zmm0", "load(arg_0)", ""] {
            assert!(!is_simple(other), "{other}");
        }
    }
}
