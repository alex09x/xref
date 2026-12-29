/*
 * XRef — the x87 control word along the code of a function
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! `fnstcw [w]; movzx eax, word ptr [w]; or ah, 0xc; mov [v], ax; fldcw [v]` turns on another rounding. The register can
//! have the word long before, also over a call that leaves it alone, and `esp` can move in between. So the words go
//! through the function with the control flow: what each register and place on the stack holds, and which one is on.
//! Of each word there are only the two bits that say how to round. `mov`, `or`, `and` and `xor` keep bits apart.

use std::collections::{BTreeMap, HashMap};

use iced_x86::{FlowControl, Instruction, InstructionInfoFactory, Mnemonic, OpAccess, OpKind, Register};

use crate::image::Image;
use crate::ssa_cfg::gpr_idx;

/// The bits of a control word that say how to round.
const ROUNDING: u16 = 0xc00;

/// The rounding that a program starts with: to the nearest number.
const START: u16 = 0;

/// What is known in front of an instruction. A word that is not known has no entry.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Words {
    registers: [Option<u16>; 16],
    places: BTreeMap<i64, u16>,
    on: Option<u16>,
}

impl Words {
    fn common(&mut self, other: &Self) {
        for (word, other) in self.registers.iter_mut().zip(other.registers) {
            *word = word.filter(|_| *word == other);
        }
        self.places.retain(|at, word| other.places.get(at) == Some(word));
        self.on = self.on.filter(|_| self.on == other.on);
    }

    fn register(&self, register: Register) -> Option<u16> {
        self.registers[gpr_idx(register)?]
    }
}

/// The rounding of the number that `ins` has in its code.
fn constant(ins: &Instruction) -> Option<u16> {
    u16::try_from(crate::scan::immediates(ins).next()? & u64::from(ROUNDING)).ok()
}

/// `word` with the operation of `ins` on a part of the register that has it.
fn changed(ins: &Instruction, word: Option<u16>) -> Option<u16> {
    let register = ins.op0_register();
    let bits = match register.size() {
        // Both bits are in the upper byte of the word.
        1 if crate::widths::is_high(register) => {
            u16::try_from((crate::scan::immediates(ins).next()? & 0xff) << 8).ok()?
        }
        1 if matches!(ins.mnemonic(), Mnemonic::Mov | Mnemonic::Or | Mnemonic::And | Mnemonic::Xor) => return word,
        _ => constant(ins)?,
    };
    match ins.mnemonic() {
        // These two do not need the word from before.
        Mnemonic::Or if bits & ROUNDING == ROUNDING => Some(ROUNDING),
        Mnemonic::And if bits & ROUNDING == 0 => Some(0),
        Mnemonic::Mov => Some(bits & ROUNDING),
        Mnemonic::Or => Some(word? | bits & ROUNDING),
        Mnemonic::And => Some(word? & bits),
        Mnemonic::Xor => Some(word? ^ bits & ROUNDING),
        _ => None,
    }
}

/// The walk over the code `insns`, which name `places` on the stack.
struct Walk<'a> {
    image: &'a Image,
    insns: &'a [Instruction],
    places: &'a HashMap<u64, i64>,
    factory: InstructionInfoFactory,
}

impl Walk<'_> {
    fn step(&mut self, at: usize, words: &mut Words) {
        let ins = &self.insns[at];
        let stack = || matches!(ins.memory_base(), Register::ESP | Register::RSP) && self.places.is_empty();
        let place = self.places.get(&ins.ip()).copied();
        let place = place.or_else(|| stack().then(|| ins.memory_displacement64().cast_signed()));
        let place = place.filter(|_| ins.memory_index() == Register::None);
        if matches!(ins.flow_control(), FlowControl::Call | FlowControl::IndirectCall) {
            let changes = crate::ssa_cfg::call_changes(self.image, crate::graph::call_target(self.image, ins));
            for (bit, word) in words.registers.iter_mut().enumerate() {
                *word = word.filter(|_| changes & (1 << bit) == 0);
            }
            return;
        }
        match ins.mnemonic() {
            Mnemonic::Fldcw => {
                let constant = crate::scan::memory_address(ins).and_then(|at| self.image.read(at, 2));
                let constant = constant.and_then(|word| Some(u16::from_le_bytes(word.try_into().ok()?) & ROUNDING));
                words.on = constant.or_else(|| place.and_then(|at| words.places.get(&at).copied()));
                return;
            }
            Mnemonic::Fninit | Mnemonic::Finit => words.on = Some(START),
            _ => {}
        }
        // The new word of the register or the place that `ins` writes.
        let from_memory = || words.places.get(&place?).copied();
        let moves = matches!(ins.mnemonic(), Mnemonic::Mov | Mnemonic::Movzx) && ins.op_count() == 2;
        let long = ins.op_kind(1) != OpKind::Register || ins.op1_register().size() >= 2;
        let new = match ins.op0_kind() {
            _ if matches!(ins.mnemonic(), Mnemonic::Fnstcw | Mnemonic::Fstcw) => words.on,
            OpKind::Register if moves && ins.op1_kind() == OpKind::Memory && ins.memory_size().size() >= 2 => {
                from_memory()
            }
            _ if moves && ins.op1_kind() == OpKind::Register && long => words.register(ins.op1_register()),
            OpKind::Register => changed(ins, words.register(ins.op0_register())),
            OpKind::Memory if ins.mnemonic() == Mnemonic::Mov && ins.memory_size().size() >= 2 => constant(ins),
            _ => None,
        };
        let writes = |access| !matches!(access, OpAccess::Read | OpAccess::CondRead | OpAccess::NoMemAccess);
        let info = self.factory.info(ins);
        if let Some(at) = place
            && info.used_memory().iter().any(|memory| memory.base() == ins.memory_base() && writes(memory.access()))
        {
            let size = i64::try_from(ins.memory_size().size()).unwrap_or(0).max(1);
            words.places.retain(|&word, _| word + 2 <= at || word >= at + size);
            words.places.extend(new.map(|word| (at, word)));
        }
        for used in info.used_registers().iter().filter(|used| writes(used.access())) {
            let Some(bit) = gpr_idx(used.register()) else { continue };
            let own = ins.op0_kind() == OpKind::Register && gpr_idx(ins.op0_register()) == Some(bit);
            words.registers[bit] = new.filter(|_| own && !matches!(used.access(), OpAccess::CondWrite));
        }
        // Without `places`, nothing says where `esp` stands behind this.
        let moves = info
            .used_registers()
            .iter()
            .any(|used| used.register().full_register() == Register::RSP && writes(used.access()));
        if moves && self.places.is_empty() {
            words.places.clear();
        }
    }
}

/// The rounding bits of the control word that is on in front of each instruction, where every way to it has the same;
/// those that a program starts with where nothing says another. `succs` are the instructions after each one.
pub fn words(
    image: &Image,
    insns: &[Instruction],
    succs: &[Vec<usize>],
    places: &HashMap<u64, i64>,
) -> Vec<Option<u16>> {
    let mut walk = Walk { image, insns, places, factory: InstructionInfoFactory::new() };
    let mut before: Vec<Option<Words>> = vec![None; insns.len()];
    before[0] = Some(Words { registers: [None; 16], places: BTreeMap::new(), on: Some(START) });
    let mut open = vec![0];
    while let Some(at) = open.pop() {
        let Some(mut words) = before[at].clone() else { continue };
        walk.step(at, &mut words);
        for &next in &succs[at] {
            let mut both = before[next].clone().unwrap_or_else(|| words.clone());
            both.common(&words);
            if before[next].as_ref() != Some(&both) {
                before[next] = Some(both);
                open.push(next);
            }
        }
    }
    before.into_iter().map(|words| words?.on).collect()
}
