/*
 * XRef — the range checks in front of jump tables
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Registers checked by `cmp r, imm` and an unsigned jump: how many indices pass. A check counts only for a dispatch
//! close after it in the same straight-line run, so one from another block cannot cut a later table.

use std::collections::HashMap;

use iced_x86::{FlowControl, Instruction, Mnemonic, OpKind, Register};

use super::immediate;

/// Instructions between a range check and its dispatch: `cmp; ja; [mov; cdqe;] lea; movsxd` is
/// a handful, so a check further back belongs to other code.
const CHECK_WINDOW: usize = 12;

/// The entries of a table that a register reaches.
#[derive(Clone, Copy, Debug)]
pub struct Reach {
    /// By how much the register has the number of the entry multiplied.
    pub by: u64,
    /// How many bytes further on the next entry stands.
    pub stride: u64,
    /// How many there are, when that is known.
    pub bound: Option<u64>,
    /// The bits that the number of an entry can have: `and eax, 5` never leaves 2.
    pub mask: u64,
}

#[derive(Default)]
pub struct Checks {
    /// How many indices of a register pass, and the instruction count at the check.
    bounds: HashMap<Register, (u64, usize)>,
    /// The registers whose check jumps away with a larger index, `ja`, so that the bound holds behind it.
    held: std::collections::HashSet<Register>,
    compared: Option<(Register, u64)>,
    /// The bits that `and eax, 0x1c` leaves in a register.
    masks: HashMap<Register, u64>,
    count: usize,
}

impl Checks {
    /// Forgets the registers that `changes` says: the code comes here again with other values in them.
    pub fn enter_loop(&mut self, changes: &mut dyn FnMut(Register) -> bool) {
        self.masks.retain(|&register, _| !changes(register));
        self.bounds.retain(|&register, _| !changes(register));
        self.compared = self.compared.filter(|&(register, _)| !changes(register));
    }

    /// The bits that masks leave in the registers.
    pub const fn masks(&self) -> &HashMap<Register, u64> {
        &self.masks
    }

    /// Goes on where jumps with the `masks` come together, with the code above when that `goes_on` to here: an index has
    /// a mask when each way has the same.
    pub fn join(&mut self, masks: HashMap<Register, u64>, goes_on: bool) {
        if goes_on {
            self.masks.retain(|register, mask| masks.get(register) == Some(mask));
        } else {
            self.masks = masks;
        }
    }

    /// How many indices of `register` pass a check in front of this instruction.
    pub fn most(&self, register: Register) -> Option<u64> {
        let close = |at: usize| self.count + 1 - at <= CHECK_WINDOW;
        self.bounds.get(&register).filter(|(_, at)| close(*at)).map(|(bound, _)| *bound)
    }

    /// The same for a check that jumps away with a larger index.
    pub fn held_behind(&self, register: Register) -> Option<u64> {
        self.most(register).filter(|_| self.held.contains(&register))
    }

    /// The entries of `width` bytes that `[register*scale+T]` reaches. `and eax, 6` leaves every second index, and what
    /// stands in the table between them is no entry.
    pub fn reach(&self, register: Register, scale: u64, width: u64) -> Option<Reach> {
        if let Some(mask) = self.masks.get(&register) {
            let by = 1 << mask.trailing_zeros();
            let stride = scale * by;
            let most = (mask / by + 1).min(self.held_behind(register).map_or(u64::MAX, |most| most.div_ceil(by)));
            return stride.is_multiple_of(width).then(|| Reach { by, stride, bound: Some(most), mask: mask / by });
        }
        let by = width.checked_div(scale).filter(|by| *by > 0)?;
        Some(Reach { by, stride: width, bound: self.most(register).map(|most| most.div_ceil(by)), mask: u64::MAX })
    }

    pub fn step(&mut self, instruction: &Instruction) {
        self.count += 1;
        if matches!(
            instruction.flow_control(),
            FlowControl::Call
                | FlowControl::IndirectCall
                | FlowControl::Return
                | FlowControl::UnconditionalBranch
                | FlowControl::IndirectBranch
                | FlowControl::Interrupt
        ) {
            // A call clobbers the checked register; after a jump or return the next instruction
            // starts a block reached some other way.
            self.bounds.clear();
            self.masks.clear();
        }
        let checked = self.compared.take();
        let written = (instruction.op0_kind() == OpKind::Register).then(|| instruction.op0_register().full_register());
        if let Some(register) = written.filter(|_| !matches!(instruction.mnemonic(), Mnemonic::Cmp | Mnemonic::Test)) {
            let copies = matches!(instruction.mnemonic(), Mnemonic::Mov | Mnemonic::Movzx);
            let source = instruction.op1_register().full_register();
            let mask = match instruction.mnemonic() {
                Mnemonic::And => immediate(instruction, 1).filter(|mask| (1..0x1_0000).contains(mask)),
                _ if copies && instruction.op1_kind() == OpKind::Register => self.masks.get(&source).copied(),
                _ => None,
            };
            match mask {
                Some(mask) => self.masks.insert(register, mask),
                None => self.masks.remove(&register),
            };
        }
        match instruction.mnemonic() {
            Mnemonic::Cmp => self.compared = written.zip(immediate(instruction, 1)),
            Mnemonic::Ja | Mnemonic::Jbe | Mnemonic::Jae | Mnemonic::Jb => {
                if let Some((register, limit)) = checked {
                    let inclusive = matches!(instruction.mnemonic(), Mnemonic::Ja | Mnemonic::Jbe);
                    if matches!(instruction.mnemonic(), Mnemonic::Ja | Mnemonic::Jae) {
                        self.held.insert(register);
                    } else {
                        self.held.remove(&register);
                    }
                    self.bounds.insert(register, (limit.saturating_add(u64::from(inclusive)), self.count));
                }
            }
            Mnemonic::Test | Mnemonic::Push => {}
            mnemonic => {
                let Some(register) = written else { return };
                // `mov ecx, eax` or `movzx eax, al` after the check carries it.
                let copies =
                    matches!(mnemonic, Mnemonic::Mov | Mnemonic::Movzx) && instruction.op1_kind() == OpKind::Register;
                let source = instruction.op1_register().full_register();
                match self.bounds.get(&source).copied().filter(|_| copies) {
                    Some(bound) => {
                        if self.held.contains(&source) {
                            self.held.insert(register);
                        } else {
                            self.held.remove(&register);
                        }
                        self.bounds.insert(register, bound)
                    }
                    None => self.bounds.remove(&register),
                };
            }
        }
    }
}
