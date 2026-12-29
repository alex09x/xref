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

use iced_x86::{Instruction, InstructionInfoFactory, MemorySize, Mnemonic, OpAccess, OpKind};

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

    /// What a comment says of a store of a `double` that rounds this way: C has no words for it.
    pub const fn note(self) -> &'static str {
        match self {
            Self::Down => " /* rounds down */",
            Self::Up => " /* rounds up */",
            Self::Zero => " /* rounds toward zero */",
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

/// The code of a function, the instructions after each one, and the places that they name on the stack.
#[derive(Clone, Copy)]
pub struct Code<'a> {
    pub insns: &'a [Instruction],
    pub nexts: &'a [Vec<usize>],
    pub places: &'a HashMap<u64, i64>,
}

impl Code<'_> {
    /// Whether only instructions that `own` knows read the word that the instruction `from` leaves on the stack, and
    /// one of them does. The place can hold something else behind another store.
    fn is_read_by(self, from: usize, own: &dyn Fn(&Instruction) -> bool) -> bool {
        let Some(&word) = self.places.get(&self.insns[from].ip()) else { return false };
        let width = i64::try_from(self.insns[from].memory_size().size()).unwrap_or(2).max(2);
        let mut factory = InstructionInfoFactory::new();
        let (mut seen, mut found) = (HashSet::new(), false);
        let mut open = self.nexts.get(from).cloned().unwrap_or_default();
        while let Some(at) = open.pop() {
            if !seen.insert(at) {
                continue;
            }
            let ins = &self.insns[at];
            let size = i64::try_from(ins.memory_size().size()).unwrap_or(0);
            // `lea` has no size: with the address anything can read the word.
            let named = self.places.get(&ins.ip()).filter(|&&place| place < word + width && place + size.max(1) > word);
            if let Some(&place) = named {
                let writes = |access| matches!(access, OpAccess::Write | OpAccess::CondWrite);
                let info = factory.info(ins);
                let mut used = info.used_memory().iter().filter(|memory| memory.base() == ins.memory_base());
                if own(ins) {
                    found = true;
                } else if !used.any(|memory| writes(memory.access())) {
                    return false;
                } else if place <= word && place + size >= word + width {
                    continue;
                }
            }
            open.extend(&self.nexts[at]);
        }
        found
    }
}

/// The stores to places on the stack that only `fldcw` reads: a word with other bits for the rounding. The
/// listing names the rounding where it counts.
pub fn words(code: Code<'_>) -> HashSet<u64> {
    let loads = |ins: &Instruction| ins.mnemonic() == Mnemonic::Fldcw;
    if !code.insns.iter().any(loads) {
        return HashSet::new();
    }
    let stores = |ins: &Instruction| {
        ins.mnemonic() == Mnemonic::Mov && ins.op0_kind() == OpKind::Memory && ins.memory_size().size() <= 4
    };
    let own = |&(at, ins): &(usize, &Instruction)| stores(ins) && code.is_read_by(at, &loads);
    code.insns.iter().enumerate().filter(own).map(|(_, ins)| ins.ip()).collect()
}

/// The instructions that set a register only for the stores `words`, one after another:
/// `movzx eax, [w]; or eax, 0xc00; mov [v], ax`.
pub fn word_parts(insns: &[Instruction], metas: &[InsnMeta], words: &HashSet<u64>) -> HashSet<u64> {
    let mut found = words.clone();
    let reads = |at: usize, web: usize| {
        let meta = &metas[at];
        meta.read_webs[..usize::from(meta.read_cnt)].iter().any(|&(_, read)| read == web)
    };
    let changes = |at: usize| {
        let mnemonic = insns[at].mnemonic();
        matches!(mnemonic, Mnemonic::Movzx | Mnemonic::Mov | Mnemonic::Or | Mnemonic::And)
    };
    loop {
        let makes = |at: usize| found.contains(&insns[at].ip());
        let made = |&at: &usize| {
            let web = metas[at].def_web.filter(|_| changes(at) && !makes(at));
            web.is_some_and(|web| {
                let own = |at: usize| metas[at].def_web == Some(web) && changes(at);
                let mut others = (0..insns.len()).filter(|&at| reads(at, web) || metas[at].def_web == Some(web));
                others.all(|at| makes(at) || own(at)) && (0..insns.len()).any(|at| makes(at) && reads(at, web))
            })
        };
        let more: Vec<u64> = (0..insns.len()).filter(made).map(|at| insns[at].ip()).collect();
        if more.is_empty() {
            return found;
        }
        found.extend(more);
    }
}

/// The instructions that keep the control word on the stack for `fldcw` alone; `parts` make another word of it.
pub fn kept_words(code: Code<'_>, parts: &HashSet<u64>) -> Vec<u64> {
    let keeps = |ins: &Instruction| matches!(ins.mnemonic(), Mnemonic::Fnstcw | Mnemonic::Fstcw);
    let own = |ins: &Instruction| ins.mnemonic() == Mnemonic::Fldcw || parts.contains(&ins.ip());
    let kept = |&(at, ins): &(usize, &Instruction)| keeps(ins) && code.is_read_by(at, &own);
    code.insns.iter().enumerate().filter(kept).map(|(_, ins)| ins.ip()).collect()
}

/// The instructions that round in another way than to the nearest one, by their address, where
/// every way to them has turned on the same rounding. `succs` are the instructions after each one, `places` those that
/// they name on the stack.
pub fn modes(
    image: &Image,
    insns: &[Instruction],
    succs: &[Vec<usize>],
    places: &HashMap<u64, i64>,
) -> HashMap<u64, Mode> {
    if succs.len() != insns.len() || !insns.iter().any(|ins| ins.mnemonic() == Mnemonic::Fldcw) {
        return HashMap::new();
    }
    let short = |ins: &Instruction| matches!(ins.memory_size(), MemorySize::Float32 | MemorySize::Float64);
    let rounds = |ins: &Instruction| match ins.mnemonic() {
        Mnemonic::Fist | Mnemonic::Fistp | Mnemonic::Frndint => true,
        Mnemonic::Fst | Mnemonic::Fstp => short(ins),
        _ => false,
    };
    let found = insns.iter().zip(super::control::words(image, insns, succs, places)).filter(|(ins, _)| rounds(ins));
    found.filter_map(|(ins, word)| Some((ins.ip(), Mode::of(word?.into())?))).collect()
}

#[cfg(test)]
mod tests {
    use super::{Mode, modes};
    use crate::image::Image;
    use iced_x86::{Decoder, DecoderOptions, Instruction};
    use std::collections::HashMap;

    fn decoded(bytes: &[u8]) -> Vec<Instruction> {
        Decoder::with_ip(32, bytes, 0x1000, DecoderOptions::NONE).into_iter().collect()
    }

    /// The rounding of the last instruction of `code`, the store, with `succs` between the instructions. In front of
    /// them stands `fnstcw [esp]`.
    fn of_store(code: &[u8], succs: &[Vec<usize>]) -> Option<Mode> {
        let insns = &decoded(&[&[0xd9, 0x3c, 0x24], code].concat());
        let after = succs.iter().map(|row| row.iter().map(|at| at + 1).collect());
        let succs = &std::iter::once(vec![1]).chain(after).collect::<Vec<_>>();
        let image = Image {
            data: Vec::new(),
            segments: Vec::new(),
            functions: Vec::new(),
            pointers: Vec::new(),
            imports: Vec::new(),
            symbols: Vec::new(),
            metadata: crate::image_format::Metadata::default(),
        };
        modes(&image, insns, succs, &HashMap::new()).get(&insns.last()?.ip()).copied()
    }

    #[test]
    fn a_store_rounds_as_the_word_before_it_says() {
        // movzx eax, word ptr [esp]; or ah, 0xc; mov [esp+2], ax; fldcw [esp+2]; fistp dword ptr [esp+4]
        let code = [
            0x0f, 0xb7, 0x04, 0x24, 0x80, 0xcc, 0x0c, 0x66, 0x89, 0x44, 0x24, 0x02, 0xd9, 0x6c, 0x24, 0x02, 0xdb, 0x5c,
            0x24, 0x04,
        ];
        let row: Vec<Vec<usize>> = vec![vec![1], vec![2], vec![3], vec![4], vec![]];
        assert_eq!(of_store(&code, &row), Some(Mode::Zero));
        // fstp qword ptr [esp+4] in place of the last one rounds like that, too.
        let double = [&code[..16], &[0xdd, 0x5c, 0x24, 0x04]].concat();
        assert_eq!(of_store(&double, &row), Some(Mode::Zero));
        // A way around the `fldcw` leaves the word that was on.
        let around = vec![vec![1], vec![2], vec![3, 4], vec![4], vec![]];
        assert_eq!(of_store(&code, &around), None);
    }

    #[test]
    fn a_word_that_the_code_replaces_is_not_the_one_from_before() {
        // mov eax, 0xc00; xor eax, eax; mov [esp+2], ax; fldcw [esp+2]; fistp dword ptr [esp+4]
        let code = [
            0xb8, 0x00, 0x0c, 0, 0, 0x31, 0xc0, 0x66, 0x89, 0x44, 0x24, 0x02, 0xd9, 0x6c, 0x24, 0x02, 0xdb, 0x5c, 0x24,
            0x04,
        ];
        let row: Vec<Vec<usize>> = vec![vec![1], vec![2], vec![3], vec![4], vec![]];
        assert_eq!(of_store(&code, &row), None);
        // mov eax, 0xc00; and al, 0xff; or ah, 4 still cuts.
        let low = [
            0xb8, 0x00, 0x0c, 0, 0, 0x24, 0xff, 0x80, 0xcc, 0x04, 0x66, 0x89, 0x44, 0x24, 0x02, 0xd9, 0x6c, 0x24, 0x02,
            0xdb, 0x5c, 0x24, 0x04,
        ];
        let long: Vec<Vec<usize>> = vec![vec![1], vec![2], vec![3], vec![4], vec![5], vec![]];
        assert_eq!(of_store(&low, &long), Some(Mode::Zero));
        // mov eax, 0xc00; xchg al, ah has the bits in the lower byte.
        let turned = [
            0xb8, 0x00, 0x0c, 0, 0, 0x86, 0xc4, 0x66, 0x89, 0x44, 0x24, 0x02, 0xd9, 0x6c, 0x24, 0x02, 0xdb, 0x5c, 0x24,
            0x04,
        ];
        assert_eq!(of_store(&turned, &row), None);
        // movzx eax, word ptr [esp]; and ah, 0xf3; or ah, 4 rounds down.
        let down = [
            0x0f, 0xb7, 0x04, 0x24, 0x80, 0xe4, 0xf3, 0x80, 0xcc, 0x04, 0x66, 0x89, 0x44, 0x24, 0x02, 0xd9, 0x6c, 0x24,
            0x02, 0xdb, 0x5c, 0x24, 0x04,
        ];
        assert_eq!(of_store(&down, &long), Some(Mode::Down));
    }

    #[test]
    fn a_word_from_elsewhere_is_not_known() {
        let row: Vec<Vec<usize>> = vec![vec![1], vec![2], vec![3], vec![4], vec![]];
        // mov [esp], cx; movzx eax, word ptr [esp]; or ah, 4; mov [esp], ax; fldcw [esp]; fistp dword ptr [esp+4]
        let unknown = [
            0x66, 0x89, 0x0c, 0x24, 0x0f, 0xb7, 0x04, 0x24, 0x80, 0xcc, 0x04, 0x66, 0x89, 0x04, 0x24, 0xd9, 0x2c, 0x24,
            0xdb, 0x5c, 0x24, 0x04,
        ];
        let long: Vec<Vec<usize>> = vec![vec![1], vec![2], vec![3], vec![4], vec![5], vec![]];
        assert_eq!(of_store(&unknown, &long), None);
        // mov word ptr [esp], 0xc7f; push eax; fldcw [esp]; nop; fistp dword ptr [esp+4]
        let moved = [0x66, 0xc7, 0x04, 0x24, 0x7f, 0x0c, 0x50, 0xd9, 0x2c, 0x24, 0x90, 0xdb, 0x5c, 0x24, 0x04];
        assert_eq!(of_store(&moved, &row), None);
        // nop in place of push eax
        let same = [&moved[..6], &[0x90], &moved[7..]].concat();
        assert_eq!(of_store(&same, &row), Some(Mode::Zero));
    }

    #[test]
    fn two_words_that_round_alike_round_as_both_say() {
        // jne 1f; mov word ptr [esp], 0x77f; jmp 2f; 1: mov word ptr [esp], 0x47f; 2: fldcw [esp]; fistp [esp+4]
        let code = [
            0x75, 0x08, 0x66, 0xc7, 0x04, 0x24, 0x7f, 0x07, 0xeb, 0x06, 0x66, 0xc7, 0x04, 0x24, 0x7f, 0x04, 0xd9, 0x2c,
            0x24, 0xdb, 0x5c, 0x24, 0x04,
        ];
        let succs = vec![vec![1, 3], vec![2], vec![4], vec![4], vec![5], vec![]];
        assert_eq!(of_store(&code, &succs), Some(Mode::Down));
    }
}
