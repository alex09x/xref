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

use iced_x86::{FlowControl, Instruction, InstructionInfoFactory, MemorySize, Mnemonic, OpAccess, OpKind, Register};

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

/// How far in front of a store the code sets the bits of the word.
const NEAR: usize = 12;

/// The rounding bits of the word that the code in front of `insns[at]` makes in `register`: it takes the word that
/// is on, which rounds to the nearest number, and sets or clears some of them.
fn made_word(insns: &[Instruction], at: usize, register: Register) -> Option<u64> {
    let full = register.full_register();
    let mut factory = InstructionInfoFactory::new();
    let (mut set, mut kept) = (0, u64::MAX);
    for ins in insns[at.saturating_sub(NEAR)..at].iter().rev() {
        let writes = factory.info(ins).used_registers().iter().any(|used| {
            used.register().full_register() == full && !matches!(used.access(), OpAccess::Read | OpAccess::CondRead)
        });
        if !writes && ins.flow_control() == FlowControl::Next {
            continue;
        }
        if ins.op0_kind() != OpKind::Register || ins.op0_register().full_register() != full {
            return None;
        }
        let shift = if crate::widths::is_high(ins.op0_register()) { 8 } else { 0 };
        let computes = matches!(ins.mnemonic(), Mnemonic::Mov | Mnemonic::Or | Mnemonic::And | Mnemonic::Xor);
        if ins.op0_register().size() == 1 && shift == 0 && computes {
            // The rounding is in the upper byte of the word.
            continue;
        }
        let bits = crate::scan::immediates(ins).next();
        match (ins.mnemonic(), bits) {
            (Mnemonic::Or, Some(bits)) => set |= bits << shift & kept,
            (Mnemonic::And, Some(bits)) if shift > 0 => kept &= bits << shift | !0xff00,
            (Mnemonic::And, Some(bits)) => kept &= bits,
            (Mnemonic::Mov, Some(bits)) => return Some(set | bits << shift & kept),
            (Mnemonic::Mov | Mnemonic::Movzx, None) => return Some(set),
            _ => return None,
        }
    }
    None
}

/// The rounding that `fldcw`, `insns[at]`, turns on.
fn loaded(image: &Image, insns: &[Instruction], at: usize, places: &HashMap<u64, i64>) -> Option<Mode> {
    let load = &insns[at];
    if let Some(word) = crate::scan::memory_address(load).and_then(|place| image.read(place, 2)) {
        return Mode::of(u64::from(u16::from_le_bytes(word.try_into().ok()?)));
    }
    let operand = |ins: &Instruction| (ins.memory_base(), ins.memory_index(), ins.memory_displacement64());
    // `esp` can stand elsewhere at the store.
    let slot = |ins: &Instruction| places.get(&ins.ip());
    let same = |ins: &Instruction| slot(load).map_or_else(|| operand(ins) == operand(load), |at| slot(ins) == Some(at));
    let stores = |ins: &Instruction| ins.mnemonic() == Mnemonic::Mov && ins.op0_kind() == OpKind::Memory && same(ins);
    // A loop can have the word ready in front of it.
    let store = insns[..at].iter().rposition(stores)?;
    let word = match insns[store].op1_kind() {
        OpKind::Register => made_word(insns, store, insns[store].op1_register()),
        _ => crate::scan::immediates(&insns[store]).next(),
    };
    word.and_then(Mode::of)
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
    let mut before: Vec<Option<Option<Mode>>> = vec![None; insns.len()];
    before[0] = Some(None);
    let mut work = vec![0];
    while let Some(at) = work.pop() {
        let mode = match insns[at].mnemonic() {
            Mnemonic::Fldcw => loaded(image, insns, at, places),
            Mnemonic::Fninit | Mnemonic::Finit => None,
            _ => before[at].flatten(),
        };
        for &next in &succs[at] {
            let met = before[next].map_or(mode, |known| known.filter(|_| known == mode));
            if before[next] != Some(met) {
                before[next] = Some(met);
                work.push(next);
            }
        }
    }
    let short = |ins: &Instruction| matches!(ins.memory_size(), MemorySize::Float32 | MemorySize::Float64);
    let rounds = |ins: &Instruction| match ins.mnemonic() {
        Mnemonic::Fist | Mnemonic::Fistp | Mnemonic::Frndint => true,
        Mnemonic::Fst | Mnemonic::Fstp => short(ins),
        _ => false,
    };
    let found = insns.iter().zip(before).filter(|(ins, _)| rounds(ins));
    found.filter_map(|(ins, mode)| Some((ins.ip(), mode.flatten()?))).collect()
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

    /// The rounding of the last instruction, the store, with `succs` between the instructions.
    fn of_store(insns: &[Instruction], succs: &[Vec<usize>]) -> Option<Mode> {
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
        let insns = decoded(&code);
        let row: Vec<Vec<usize>> = vec![vec![1], vec![2], vec![3], vec![4], vec![]];
        assert_eq!(of_store(&insns, &row), Some(Mode::Zero));
        // fstp qword ptr [esp+4] in place of the last one rounds like that, too.
        let double = [&code[..16], &[0xdd, 0x5c, 0x24, 0x04]].concat();
        assert_eq!(of_store(&decoded(&double), &row), Some(Mode::Zero));
        // A way around the `fldcw` leaves the word that was on.
        let around = vec![vec![1], vec![2], vec![3, 4], vec![4], vec![]];
        assert_eq!(of_store(&insns, &around), None);
    }

    #[test]
    fn a_word_that_the_code_replaces_is_not_the_one_from_before() {
        // mov eax, 0xc00; xor eax, eax; mov [esp+2], ax; fldcw [esp+2]; fistp dword ptr [esp+4]
        let code = [
            0xb8, 0x00, 0x0c, 0, 0, 0x31, 0xc0, 0x66, 0x89, 0x44, 0x24, 0x02, 0xd9, 0x6c, 0x24, 0x02, 0xdb, 0x5c, 0x24,
            0x04,
        ];
        let row: Vec<Vec<usize>> = vec![vec![1], vec![2], vec![3], vec![4], vec![]];
        assert_eq!(of_store(&decoded(&code), &row), None);
        // mov eax, 0xc00; and al, 0xff; or ah, 4 still cuts.
        let low = [
            0xb8, 0x00, 0x0c, 0, 0, 0x24, 0xff, 0x80, 0xcc, 0x04, 0x66, 0x89, 0x44, 0x24, 0x02, 0xd9, 0x6c, 0x24, 0x02,
            0xdb, 0x5c, 0x24, 0x04,
        ];
        let long: Vec<Vec<usize>> = vec![vec![1], vec![2], vec![3], vec![4], vec![5], vec![]];
        assert_eq!(of_store(&decoded(&low), &long), Some(Mode::Zero));
        // mov eax, 0xc00; xchg al, ah has the bits in the lower byte.
        let turned = [
            0xb8, 0x00, 0x0c, 0, 0, 0x86, 0xc4, 0x66, 0x89, 0x44, 0x24, 0x02, 0xd9, 0x6c, 0x24, 0x02, 0xdb, 0x5c, 0x24,
            0x04,
        ];
        assert_eq!(of_store(&decoded(&turned), &row), None);
        // movzx eax, word ptr [esp]; and ah, 0xf3; or ah, 4 rounds down.
        let down = [
            0x0f, 0xb7, 0x04, 0x24, 0x80, 0xe4, 0xf3, 0x80, 0xcc, 0x04, 0x66, 0x89, 0x44, 0x24, 0x02, 0xd9, 0x6c, 0x24,
            0x02, 0xdb, 0x5c, 0x24, 0x04,
        ];
        assert_eq!(of_store(&decoded(&down), &long), Some(Mode::Down));
    }
}
