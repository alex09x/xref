/*
 * XRef — the register stack of the x87 unit in pseudo-C
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! The x87 unit works on a stack of eight registers of 80 bits. Each place of it is one variable in pseudo-C,
//! `x87_0` the lowest, since a compiler keeps the depth the same on every way to an instruction
//! ([`depth`]). A function returns a `long double` in `st(0)`, on 32-bit x86 any number in floating point (#578).

use std::collections::{HashMap, HashSet};

use iced_x86::{CpuidFeature, Instruction, Mnemonic, OpKind};

use crate::expr::State;
use crate::idents::{has_ident, replace_ident};

mod calls;
mod control;
mod depth;
pub mod lift;
pub mod literal;
mod rounding;
pub mod status;
pub mod text;

pub use depth::{Leaves, stack};

/// The type of the values.
pub const F80: &str = "f80";

/// The variable of the place `index` of the stack, counted from the bottom.
pub fn home(index: usize) -> String {
    format!("x87_{index}")
}

/// Whether `ins` belongs to the x87 unit.
pub fn is_x87(ins: &Instruction) -> bool {
    use CpuidFeature as F;
    let unit = |feature: &F| matches!(feature, F::FPU | F::FPU287 | F::FPU287XL_ONLY | F::FPU387 | F::FPU387SL_ONLY);
    let registers = || (0..ins.op_count()).any(|at| ins.op_kind(at) == OpKind::Register && ins.op_register(at).is_st());
    ins.cpuid_features().iter().any(unit) || matches!(ins.mnemonic(), Mnemonic::Fisttp | Mnemonic::Wait) || registers()
}

/// What the x87 stack holds in a function.
#[derive(Clone, Debug, Default)]
pub struct Stack {
    /// The depth before each instruction, by its address.
    before: HashMap<u64, usize>,
    /// The places of the stack that code behind an instruction still reads, as bits from the bottom.
    live: HashMap<u64, u8>,
    /// The calls that leave a number in `st(0)`.
    results: HashSet<u64>,
    /// How many values a call takes from the stack, when it takes any.
    takes: HashMap<u64, usize>,
    /// How many values the caller has left there for the function.
    pub parameters: usize,
    /// Whether the function returns with one value there.
    pub returns: bool,
    /// Whether the depths are known: else a value has no name behind the end of its block.
    pub known: bool,
    /// How the instructions round that do not round to the nearest number.
    modes: HashMap<u64, rounding::Mode>,
    /// The instructions after each one.
    nexts: Vec<Vec<usize>>,
    /// What makes and stores a control word that only changes the rounding.
    words: HashSet<u64>,
}

impl Stack {
    /// Whether the call at `ip` leaves a number in `st(0)`.
    pub fn has_result(&self, ip: u64) -> bool {
        self.results.contains(&ip)
    }

    /// Finds the control words that the code keeps in `places` on the stack, and where they are on.
    pub fn find_words(&mut self, image: &crate::image::Image, insns: &[Instruction], places: &HashMap<u64, i64>) {
        self.words = rounding::words(rounding::Code { insns, nexts: &self.nexts, places });
        self.modes = rounding::modes(image, insns, &self.nexts, places);
    }

    /// Adds the instructions that only make a control word in a register: `movzx eax, [w]; or ah, 0xc`.
    pub fn find_word_parts(
        &mut self,
        insns: &[Instruction],
        metas: &[crate::ssa_webs::InsnMeta],
        places: &HashMap<u64, i64>,
    ) {
        if !self.words.is_empty() {
            self.words = rounding::word_parts(insns, metas, &self.words);
        }
        let nexts = std::mem::take(&mut self.nexts);
        let kept = rounding::kept_words(rounding::Code { insns, nexts: &nexts, places }, &self.words);
        self.words.extend(kept);
    }

    /// Whether the instruction at `ip` only stores or makes a control word.
    pub fn makes_word(&self, ip: u64) -> bool {
        self.words.contains(&ip)
    }

    /// The values at the start of the block at `ip`.
    pub fn at_entry(&self, ip: u64) -> Vec<String> {
        (0..self.before.get(&ip).copied().unwrap_or(0)).map(home).collect()
    }

    /// Takes the arguments of the call at `ip` from the stack, the first one first.
    pub fn arguments(&self, ip: u64, state: &mut State) -> Vec<String> {
        let count = self.takes.get(&ip).copied().unwrap_or(0).min(state.x87.len());
        state.x87.split_off(state.x87.len() - count)
    }
}

/// The end of a block: each value on the stack goes into the variable of its place. `ip` names the lines.
pub fn flush(stack: &Stack, state: &mut State, ip: u64, lines: &mut Vec<String>) {
    if !stack.known {
        // Nothing says which value the next block finds where.
        for (at, value) in state.x87.drain(..).rev().enumerate() {
            lines.push(format!("/* st({at}) = {value} at the end of this block */"));
        }
        return;
    }
    let mut values = std::mem::take(&mut state.x87);
    let live = stack.live.get(&ip).copied().unwrap_or(u8::MAX);
    let kept = |at: &usize| live & 1 << at.min(&7) != 0 && values[*at] != home(*at);
    let changed: Vec<usize> = (0..values.len()).filter(kept).collect();
    for &at in &changed {
        let name = home(at);
        // Another value, or a condition behind the block, still reads what the place had.
        let read = changed.iter().any(|&other| other > at && has_ident(&values[other], &name));
        let asked = state.flags.as_mut().is_some_and(|flags| flags.texts().any(|text| has_ident(text, &name)));
        if read || asked {
            let old = format!("fp_{ip:x}_{at}");
            lines.push(format!("{F80} {old} = {name};"));
            let flags = state.flags.iter_mut().flat_map(crate::cond::Flags::texts);
            for text in values.iter_mut().skip(at + 1).chain(flags) {
                *text = replace_ident(text, &name, &old);
            }
        }
        lines.push(format!("{name} = {};", values[at]));
    }
    state.x87 = (0..values.len()).map(home).collect();
}

/// The declarations of the places that `lines` name; `parameters` of them are in the header.
pub fn declarations(lines: &[String], parameters: usize) -> Vec<String> {
    let used = |name: &String| lines.iter().any(|line| has_ident(line, name));
    (parameters..8).map(home).filter(used).map(|name| format!("  {F80} {name};")).collect()
}

#[cfg(test)]
mod tests;
