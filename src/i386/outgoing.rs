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

use crate::expr::State;
use crate::image::Image;

/// On 32-bit x86 a value stored at `[esp+N]` is the next call's stack argument N / 4. One of 8 bytes or more has
/// more than one place, the others are empty.
pub fn put(state: &mut State, ins: &Instruction, text: &str) {
    let stores = crate::abi::current() == crate::abi::Abi::I386
        && ins.op0_kind() == OpKind::Memory
        && ins.memory_base().full_register() == Register::RSP
        && ins.memory_index() == Register::None;
    if stores {
        let at = ins.memory_displacement64().cast_signed();
        let places = crate::fpu::lift::memory_type(ins.memory_size()).map_or(1, crate::stack_args::places);
        // `push ecx; push ecx; fstp qword ptr [esp]`: the pushes only make room.
        let first = usize::try_from(at / 4).unwrap_or(usize::MAX);
        let count = state.pushed.len();
        if first < count {
            for place in 0..places.min(count - first) {
                state.pushed[count - 1 - first - place] = if place == 0 { text.to_owned() } else { String::new() };
            }
            return;
        }
        let at = at - 4 * i64::try_from(count).unwrap_or(0);
        state.outgoing.insert(at, text.to_owned());
        state
            .outgoing
            .extend((1..places).filter_map(|place| Some((at + 4 * i64::try_from(place).ok()?, String::new()))));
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

/// The stack arguments of the next call: as many as the callee reads when it is known, else what the code has
/// pushed and the places that it has stored to without a gap.
pub fn arguments(image: &Image, state: &mut State, callee: Option<&Range<u64>>) -> Vec<String> {
    let allocated = std::mem::take(&mut state.allocated);
    let stored = std::mem::take(&mut state.outgoing);
    if !state.stack_args.is_empty() {
        return Vec::new();
    }
    let sig = callee.map(|function| (function, crate::sig::fn_sig(image, function)));
    let wanted = sig.as_ref().map(|(function, sig)| super::conv::stack_arg_count(image, function, sig));
    let mut places: Vec<String> = state.pushed.drain(..).rev().collect();
    let pushed = places.len();
    // A known callee says how many of the places in front of the pushes are its own.
    if pushed == 0 || allocated || wanted.is_some() {
        let above = (0i64..).map_while(|place| stored.get(&(place * 4)).cloned());
        places.extend(above.take(wanted.map_or(usize::MAX, |wanted| wanted.saturating_sub(pushed))));
    }
    crate::stack_numbers::arguments(&places, sig.as_ref().map(|(_, sig)| &sig.stack.types), &state.numbers)
}
