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
}

/// The address of the sign mask that `ins` loads into a register.
fn load(image: &Image, ins: &Instruction) -> Option<u64> {
    let _ = xmm_index(ins.op0_register()).filter(|_| ins.op0_kind() == OpKind::Register)?;
    crate::float_alu::loads(ins)
        .then(|| crate::float_alu::rip_memory_address(ins))
        .flatten()
        .filter(|&address| crate::float_alu::is_mask(image, address))
}

impl Masks {
    /// `kill` are the registers that each instruction writes, and `succs` the instructions after it.
    pub fn find(image: &Image, insns: &[Instruction], kill: &[u16], succs: &[Vec<usize>]) -> Self {
        let loads: HashMap<usize, u64> =
            insns.iter().enumerate().filter_map(|(at, ins)| Some((at, load(image, ins)?))).collect();
        let mut found = Self::default();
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

    /// Whether some instruction uses the constant that `ins` loads as a mask of the sign.
    pub fn is_load(&self, ins: &Instruction) -> bool {
        crate::float_alu::loads(ins)
            && crate::float_alu::rip_memory_address(ins).is_some_and(|address| self.loaded.contains(&address))
    }
}
