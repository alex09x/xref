/*
 * XRef — sign masks that registers hold
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! The constant that a register brings to `andpd`, `xorpd` and the like. A compiler loads the mask of `fabs`
//! once before a loop, so the load is in another block than its uses (#567).

use std::collections::{HashMap, HashSet};

use iced_x86::{Instruction, OpKind};

use crate::image::Image;
use crate::sig::xmm::{is_reg_copy, reg_operand, xmm_index};

/// For each of `xmm0`..`xmm15`, the address of the mask that it holds.
type Held = [Option<u64>; 16];

#[derive(Default)]
pub struct Masks {
    /// By the address of an instruction and the register that it reads: the address of the constant.
    uses: HashMap<(u64, u8), u64>,
    /// The constants among them.
    loaded: HashSet<u64>,
    /// By the address of an instruction that loads a mask: the address of the constant.
    loads: HashMap<u64, u64>,
}

/// The address of the sign mask that `insns[at]` loads into a register.
fn load(image: &Image, insns: &[Instruction], at: usize, is_target: &dyn Fn(usize) -> bool) -> Option<u64> {
    let ins = &insns[at];
    let _ = xmm_index(ins.op0_register()).filter(|_| ins.op0_kind() == OpKind::Register)?;
    crate::float_alu::loads(ins)
        .then(|| crate::float_alu::address::before(insns, at, is_target))
        .flatten()
        .filter(|&address| crate::float_alu::is_mask(image, address))
}

impl Masks {
    /// `kill` are the registers that each instruction writes, and `succs` the instructions after it.
    pub fn find(image: &Image, insns: &[Instruction], kill: &[u16], succs: &[Vec<usize>]) -> Self {
        let mut targets = vec![false; insns.len()];
        for (at, next) in succs.iter().enumerate().flat_map(|(at, next)| next.iter().map(move |&next| (at, next))) {
            targets[next] |= next != at + 1;
        }
        let is_target = |at: usize| targets.get(at).copied().unwrap_or(false);
        let loads: HashMap<usize, u64> =
            (0..insns.len()).filter_map(|at| Some((at, load(image, insns, at, &is_target)?))).collect();
        let by_ip = loads.iter().map(|(&at, &address)| (insns[at].ip(), address)).collect();
        let mut found = Self { loads: by_ip, ..Self::default() };
        if loads.is_empty() {
            return found;
        }
        let mut before: Vec<Option<Held>> = vec![None; insns.len()];
        before[0] = Some([None; 16]);
        let mut work = vec![0];
        while let Some(at) = work.pop() {
            let Some(mut held) = before[at] else { continue };
            let copied = is_reg_copy(&insns[at])
                .then(|| reg_operand(&insns[at], 1).and_then(|from| held[usize::from(from)]))
                .flatten();
            for register in (0..16).filter(|register| kill[at] & (1 << register) != 0) {
                held[register] = copied.or_else(|| loads.get(&at).copied());
            }
            for &next in &succs[at] {
                let met = before[next].map_or(held, |other| {
                    std::array::from_fn(|index| other[index].filter(|_| other[index] == held[index]))
                });
                if before[next] != Some(met) {
                    before[next] = Some(met);
                    work.push(next);
                }
            }
        }
        for (ins, held) in insns.iter().zip(&before) {
            let Some(held) = held else { continue };
            for operand in 0..ins.op_count() {
                let Some(register) = reg_operand(ins, operand) else { continue };
                let masked = |&address: &u64| crate::float_alu::is_masked(image, ins, operand, address);
                if let Some(address) = held[usize::from(register)].filter(masked) {
                    found.uses.insert((ins.ip(), register), address);
                    found.loaded.insert(address);
                }
            }
        }
        found
    }

    /// The registers that the instruction at `ip` reads only for the mask that they hold.
    pub fn registers(&self, ins: &Instruction) -> u16 {
        let registers = (0..ins.op_count()).filter_map(|operand| reg_operand(ins, operand));
        registers.filter(|&register| self.uses.contains_key(&(ins.ip(), register))).fold(0, |all, one| all | 1 << one)
    }

    /// The address of the mask in the register `register` at the instruction at `ip`.
    pub fn at(&self, ip: u64, register: u8) -> Option<u64> {
        self.uses.get(&(ip, register)).copied()
    }

    /// The address of the constant that `ins` loads, when some instruction uses it as a mask of the sign.
    pub fn loaded_by(&self, ins: &Instruction) -> Option<u64> {
        self.loads.get(&ins.ip()).copied().filter(|address| self.loaded.contains(address))
    }
}
