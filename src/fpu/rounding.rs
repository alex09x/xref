/*
 * XRef — how x87 code rounds to a whole number
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! `fistp` and `frndint` round as the control word says: to the nearest whole number, unless the code has just
//! loaded another word. A cast from a `long double` to an integer does that: it sets both bits of the
//! rounding field (0xc00) around the store.

use std::collections::{HashMap, HashSet};

use iced_x86::{Instruction, Mnemonic, OpKind, Register};

use crate::image::Image;
use crate::ssa_webs::InsnMeta;

/// The rounding of the control word, when it is not to the nearest whole number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Down,
    Up,
    Zero,
}

impl Mode {
    const fn of(word: u64) -> Option<Self> {
        match word & 0xc00 {
            0x400 => Some(Self::Down),
            0x800 => Some(Self::Up),
            0xc00 => Some(Self::Zero),
            _ => None,
        }
    }

    /// The function of `math.h` that rounds this way.
    pub const fn function(self) -> &'static str {
        match self {
            Self::Down => "floorl",
            Self::Up => "ceill",
            Self::Zero => "truncl",
        }
    }
}

/// How far in front of a store the code sets the bits of the word.
const NEAR: usize = 12;

/// The bits that the code in front of `insns[at]` sets in `register`.
fn set_bits(insns: &[Instruction], at: usize, register: Register) -> Option<u64> {
    let near = insns[at.saturating_sub(NEAR)..at].iter().rev();
    let writes = |ins: &&Instruction| {
        ins.op0_kind() == OpKind::Register && ins.op0_register().full_register() == register.full_register()
    };
    near.filter(writes).find_map(|ins| {
        let sets = matches!(ins.mnemonic(), Mnemonic::Or | Mnemonic::Mov);
        let bits = crate::scan::immediates(ins).next().filter(|_| sets)?;
        Some(if crate::widths::is_high(ins.op0_register()) { bits << 8 } else { bits })
    })
}

/// The rounding that `fldcw`, `insns[at]`, turns on.
fn loaded(image: &Image, insns: &[Instruction], at: usize) -> Option<Mode> {
    let load = &insns[at];
    if let Some(word) = crate::scan::memory_address(load).and_then(|place| image.read(place, 2)) {
        return Mode::of(u64::from(u16::from_le_bytes(word.try_into().ok()?)));
    }
    let place = |ins: &Instruction| (ins.memory_base(), ins.memory_index(), ins.memory_displacement64());
    let stores = |ins: &Instruction| {
        ins.mnemonic() == Mnemonic::Mov && ins.op0_kind() == OpKind::Memory && place(ins) == place(load)
    };
    // A loop can have the word ready in front of it.
    let store = insns[..at].iter().rposition(stores)?;
    let word = match insns[store].op1_kind() {
        OpKind::Register => set_bits(insns, store, insns[store].op1_register()),
        _ => crate::scan::immediates(&insns[store]).next(),
    };
    word.and_then(Mode::of)
}

/// The stores to places on the stack that only `fldcw` reads: a word with other bits for the rounding. The
/// listing names the rounding where it counts.
pub fn words(insns: &[Instruction], places: &HashMap<u64, i64>) -> HashSet<u64> {
    let named = || insns.iter().filter_map(|ins| Some((ins, places.get(&ins.ip())?)));
    let loads = |ins: &Instruction| ins.mnemonic() == Mnemonic::Fldcw;
    let stores = |ins: &Instruction| ins.mnemonic() == Mnemonic::Mov && ins.op0_kind() == OpKind::Memory;
    let read: HashSet<i64> = named().filter(|(ins, _)| loads(ins)).map(|(_, &place)| place).collect();
    let others = named().filter(|(ins, _)| !loads(ins) && !stores(ins)).map(|(_, &place)| place).collect();
    let words: HashSet<i64> = &read - &others;
    named().filter(|(ins, place)| stores(ins) && words.contains(place)).map(|(ins, _)| ins.ip()).collect()
}

/// The instructions that set a register only for the stores `words`.
pub fn word_parts(insns: &[Instruction], metas: &[InsnMeta], words: &HashSet<u64>) -> Vec<u64> {
    let reads = |at: usize, web: usize| {
        let meta = &metas[at];
        meta.read_webs[..usize::from(meta.read_cnt)].iter().any(|&(_, read)| read == web)
    };
    let stores = |at: usize| words.contains(&insns[at].ip());
    let changes = |at: usize| {
        let mnemonic = insns[at].mnemonic();
        matches!(mnemonic, Mnemonic::Movzx | Mnemonic::Mov | Mnemonic::Or | Mnemonic::And)
    };
    let made = |&at: &usize| {
        let web = metas[at].def_web.filter(|_| changes(at));
        web.is_some_and(|web| {
            let own = |at: usize| metas[at].def_web == Some(web);
            let mut others = (0..insns.len()).filter(|&at| reads(at, web) || own(at));
            others.all(|at| stores(at) || own(at) && changes(at))
                && (0..insns.len()).any(|at| stores(at) && reads(at, web))
        })
    };
    (0..insns.len()).filter(made).map(|at| insns[at].ip()).collect()
}

/// The instructions that round to a whole number in another way than to the nearest one, by their address.
pub fn modes(image: &Image, insns: &[Instruction]) -> HashMap<u64, Mode> {
    let (mut found, mut mode) = (HashMap::new(), None);
    for (at, ins) in insns.iter().enumerate() {
        match ins.mnemonic() {
            Mnemonic::Fldcw => mode = loaded(image, insns, at),
            Mnemonic::Fninit | Mnemonic::Finit => mode = None,
            Mnemonic::Fist | Mnemonic::Fistp | Mnemonic::Frndint => {
                found.extend(mode.map(|mode| (ins.ip(), mode)));
            }
            _ => {}
        }
    }
    found
}
