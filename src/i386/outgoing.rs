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
        let places = crate::fpu::lift::memory_type(ins.memory_size()).map_or(1, crate::stack_args::places);
        put_at(state, ins.memory_displacement64().cast_signed(), places, text);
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
