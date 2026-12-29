/*
 * XRef — the stack arguments of a call in 32-bit x86 code
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! 32-bit code pushes the arguments of a call, or stores them at `[esp]`, `[esp+4]`, ... in front of it. A
//! `double` has two places there and a `long double` three. `sub esp, 8; fstp qword ptr [esp]` pushes one.

use std::ops::Range;

use iced_x86::{Instruction, Mnemonic, OpKind, Register};

use crate::c_step::FnCtx;
use crate::expr::State;
use crate::i386::passed::Crossed;
use crate::image::Image;

/// On 32-bit x86 a value stored at `[esp+N]` is the next call's stack argument N / 4. One of 8 bytes or more has
/// more than one place, the others are empty.
pub fn put(ctx: &FnCtx<'_>, state: &mut State, ins: &Instruction, text: &str) {
    let stores = crate::abi::current() == crate::abi::Abi::I386
        && ins.op0_kind() == OpKind::Memory
        && ins.memory_base().full_register() == Register::RSP
        && ins.memory_index() == Register::None;
    if stores {
        let places = crate::fpu::lift::memory_type(ins.memory_size()).map_or(1, crate::stack_args::places);
        put_at(state, ins.memory_displacement64().cast_signed(), places, text);
        wait(ctx, state, ins, text);
    }
}

/// Notes the argument `text` that `ins` stores for a call by its place on the stack: what the code pushes or stores
/// behind it can leave it where it is.
fn wait(ctx: &FnCtx<'_>, state: &mut State, ins: &Instruction, text: &str) {
    let stack = &ctx.ssa.stack;
    let Some(norm) = stack.norm_by_ip.get(&ins.ip()).filter(|_| stack.passed.passes(ins.ip())) else { return };
    let places = crate::fpu::lift::memory_type(ins.memory_size()).map_or(1, crate::stack_args::places);
    for (place, at) in (0..places).zip((norm + stack.frame_sp..).step_by(4)) {
        state.waiting.insert(at, if place == 0 { text.to_owned() } else { String::new() });
    }
}

/// Puts `text`, which takes `places` of the stack, at `[esp+at]`.
fn put_at(state: &mut State, at: i64, places: usize, text: &str) {
    // `push ecx; push ecx; fstp qword ptr [esp]`: the pushes only make room.
    let first = usize::try_from(at / 4).unwrap_or(usize::MAX);
    let count = state.pushed.len();
    for place in 0..places {
        let value = if place == 0 { text.to_owned() } else { String::new() };
        if let Some(pushed) = count.checked_sub(first.saturating_add(place + 1)) {
            state.pushed[pushed] = value;
        } else {
            let inside = i64::try_from(place).unwrap_or(0) - i64::try_from(count).unwrap_or(0);
            state.outgoing.insert(at + 4 * inside, value);
        }
    }
}

/// `sub esp, 8` makes room for an argument above those that the code has pushed or stored before, and so does
/// `lea esp, [esp-8]`.
pub fn allocate(state: &mut State, ins: &Instruction) -> bool {
    let room = match ins.mnemonic() {
        Mnemonic::Sub => crate::scan::immediates(ins).next().map_or(0, u64::cast_signed),
        Mnemonic::Lea if ins.memory_base().full_register() == Register::RSP => -crate::stack_pointer::displacement(ins),
        _ => 0,
    };
    if room <= 0 {
        return false;
    }
    let pushed = std::mem::take(&mut state.pushed);
    let above = room + 4 * i64::try_from(pushed.len()).unwrap_or(0);
    let before = std::mem::take(&mut state.outgoing).into_iter().filter(|_| state.allocated);
    let before = before.map(|(at, value)| (at + above, value));
    state.outgoing =
        pushed.into_iter().rev().zip(0..).map(|(value, place)| (room + 4 * place, value)).chain(before).collect();
    state.allocated = true;
    true
}

/// The place where the `mov` `ins` stores the argument `text`, as C reads it, when the call would read `text` too
/// late.
pub fn named(ctx: &FnCtx<'_>, state: &State, ins: &Instruction, text: &str) -> Option<String> {
    let stack = &ctx.ssa.stack;
    passed_late(ctx, state, ins, text)?;
    // `[esp+8]` can be the upper half of the number at `[esp+4]`, which another call takes.
    let part = crate::stack_numbers::part(stack, ins);
    part.or_else(|| stack.norm_by_ip.get(&ins.ip()).map(|&norm| crate::expr::stack_name(norm)))
}

/// The place on the stack, from `esp` at the entry, where `ins` passes `text` when the call would read it too late.
pub fn passed_late(ctx: &FnCtx<'_>, state: &State, ins: &Instruction, text: &str) -> Option<i64> {
    let (place, crossed) = ctx.ssa.stack.passed.writer(ins.ip())?;
    (crossed.block || changes(ctx, state, text, crossed)).then_some(*place)
}

/// Whether `text` can have another value behind what stands in `crossed`: it loads from memory, or names a place on
/// the stack that is written there.
fn changes(ctx: &FnCtx<'_>, state: &State, text: &str, crossed: &Crossed) -> bool {
    // The variables that stand for registers, which `keep_passed` looks after, and the types in casts.
    const REGISTERS: [&str; 6] = ["v_", "ptr_", "fp_", "old_", "x87_", "prod_"];
    const TYPES: [&str; 5] = ["void", "const", "usize", "struct", "NULL"];
    if crate::outgoing::is_simple(text) && text.starts_with(['"', '&']) {
        return false;
    }
    let stack = &ctx.ssa.stack;
    let local = |name: &str| {
        let bytes = ctx.types.declared_bits(name).map_or(4, |bits| i64::from(bits) / 8).max(4);
        if let Some(slot) = name.strip_prefix("slot_") {
            let (digits, sign) = slot.strip_prefix('m').map_or((slot, 1), |below| (below, -1));
            let norm = sign * i64::from_str_radix(digits, 16).ok()?;
            let open = stack.slots.get(&norm).is_some_and(|slot| slot.addr_taken);
            return Some((norm + stack.frame_sp, bytes, open));
        }
        let index = name.strip_prefix("arg_")?.parse::<usize>().ok()?.checked_sub(state.stack_arg_first)?;
        Some((crate::stack_args::Place { index, ..crate::stack_args::Place::default() }.offset(), bytes, false))
    };
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let mut names = text.split(|c| !word(c)).filter(|name| name.starts_with(|c: char| c.is_ascii_alphabetic()));
    let changed = names.clone().any(|name| {
        local(name).is_some_and(|(at, bytes, open)| {
            crossed.memory && open
                || crossed.stack.iter().any(|&place| place + crate::abi::ptr() > at && place < at + bytes)
        })
    });
    let global = |name: &str| {
        let number = name.trim_start_matches(|c: char| c.is_ascii_alphabetic());
        let ty = TYPES.contains(&name) || !number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit());
        local(name).is_none() && !ty && !REGISTERS.iter().any(|start| name.starts_with(start))
    };
    let loads = text.contains("*(") || text.contains('[') || text.contains("->");
    let calls = text.match_indices('(').any(|(at, _)| text[..at].ends_with(word));
    changed || (loads || calls) && (crossed.memory || crossed.local) || crossed.memory && names.any(global)
}

/// The stack arguments of the next call: as many as it takes when that is known, else what the code has pushed and the
/// places that it has stored to without a gap. What it leaves on the stack waits for another call.
pub fn arguments(image: &Image, state: &mut State, callee: Option<&Range<u64>>) -> Vec<String> {
    let allocated = std::mem::take(&mut state.allocated);
    let mut stored = std::mem::take(&mut state.outgoing);
    let call = state.call.take();
    if !state.stack_args.is_empty() {
        return Vec::new();
    }
    let sig = callee.map(|function| (function, crate::sig::fn_sig(image, function)));
    let wanted = sig.as_ref().filter(|(_, sig)| sig.stack.taken.is_empty());
    let wanted = wanted.map(|(function, sig)| super::conv::stack_arg_count(image, function, sig));
    let wanted = wanted.or_else(|| call.and_then(|call| call.count));
    let mut places: Vec<String> = state.pushed.drain(..).rev().collect();
    let pushed = places.len();
    let place = |index: usize| call.map(|call| call.sp + 4 * i64::try_from(index).unwrap_or(0));
    if let Some(call) = call {
        // What the code has pushed or stored anew stands there no more, nor what it has taken away.
        state.waiting.retain(|&at, _| at >= call.sp + 4 * i64::try_from(pushed).unwrap_or(0));
    }
    if let Some(wanted) = wanted {
        for (index, text) in places.drain(pushed.min(wanted)..).enumerate() {
            state.waiting.extend(place(wanted + index).map(|at| (at, text)));
        }
    }
    // A known callee says how many of the places in front of the pushes are its own.
    if pushed == 0 || allocated || wanted.is_some() {
        let most = wanted.unwrap_or_else(|| call.map_or(usize::MAX, |call| call.filled.max(pushed)));
        while places.len() < most {
            let index = places.len();
            let near = stored.remove(&(4 * i64::try_from(index - pushed.min(index)).unwrap_or(0)));
            let known = call.is_some_and(|call| index < call.filled);
            let far = place(index).filter(|_| known || near.is_some()).and_then(|at| state.waiting.remove(&at));
            let Some(text) = near.or(far) else { break };
            places.push(text);
        }
    }
    // A value that is stored for the next call but one stays there.
    for (at, text) in stored.into_iter().filter(|_| wanted.is_some()) {
        let index = usize::try_from(at / 4).ok().map(|above| above + pushed);
        state.waiting.extend(index.and_then(place).map(|at| (at, text)));
    }
    // A register without a value only aligns the stack.
    let nothing = |text: &String| {
        crate::expr::CALLEE_SAVED.iter().chain(&crate::abi::VOLATILE).any(|reg| crate::expr::reg_name(*reg) == *text)
    };
    while wanted.is_none() && places.last().is_some_and(nothing) {
        places.pop();
    }
    crate::stack_numbers::arguments(&places, sig.as_ref().map(|(_, sig)| &sig.stack.types), &state.numbers)
}

#[cfg(test)]
mod tests {
    use super::{allocate, put_at};
    use crate::expr::State;
    use iced_x86::{Decoder, DecoderOptions, Instruction};

    fn one(bytes: &[u8]) -> Instruction {
        Decoder::with_ip(32, bytes, 0x1000, DecoderOptions::NONE).decode()
    }

    #[test]
    fn a_number_goes_over_the_pushes_and_the_room_behind_them() {
        // sub esp, 8 behind two pushes
        let mut state = State { pushed: vec!["a".to_owned(), "b".to_owned()], ..State::default() };
        assert!(allocate(&mut state, &one(&[0x83, 0xec, 0x08])));
        assert_eq!(state.outgoing.iter().map(|(&at, text)| (at, &**text)).collect::<Vec<_>>(), [(8, "b"), (12, "a")]);
        // push c; fstp qword ptr [esp]: the number has the place of the push and the next one.
        state.pushed.push("c".to_owned());
        put_at(&mut state, 0, 2, "fp_1");
        assert_eq!(state.pushed, ["fp_1"]);
        assert_eq!(state.outgoing.get(&0).map(String::as_str), Some(""));
    }
}
