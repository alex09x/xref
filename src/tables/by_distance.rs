/*
 * XRef — jump tables that hold distances from themselves
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! `lea rcx, [rip+T]; movsxd rax, dword ptr [rcx+rdi*4]; add rax, rcx; jmp rax`, and what GCC writes for it without
//! optimization: `lea rdx, [rax*4]; lea rax, [rip+T]; mov eax, [rdx+rax]; cdqe; ...`.

use std::collections::{HashMap, HashSet};

use iced_x86::{FlowControl, Instruction, Mnemonic, OpKind, Register};

use super::checks::{Checks, Reach};
use super::{Dispatch, Entry, multiplies};

/// Follows the addresses that the code takes by their distance from `rip`.
#[derive(Default)]
pub struct ByDistance {
    leas: HashMap<Register, u64>,
    /// The registers that hold an index multiplied by 4, with the indices that pass the check.
    multiplied: HashMap<Register, Option<u64>>,
}

impl ByDistance {
    /// The addresses in the registers.
    pub fn addresses(&self) -> HashMap<Register, u64> {
        self.leas.clone()
    }

    /// Goes on with the `addresses` that the code in front of a jump to here has. What that does not know stays: it can
    /// come from another jump, and so can all when the code above `goes_on` to here.
    pub fn enter(&mut self, addresses: HashMap<Register, u64>, goes_on: bool) {
        for (register, address) in addresses {
            if !goes_on || !self.leas.contains_key(&register) {
                self.leas.insert(register, address);
            }
        }
    }

    /// The load from a table that `instruction` is.
    pub fn step(&mut self, instruction: &Instruction, checks: &Checks) -> Option<Dispatch> {
        let written = instruction.op0_register().full_register();
        let found = |table, reach: Reach, multiplied| {
            let (ip, entry, Reach { stride, bound, mask, .. }) = (instruction.ip(), Entry::Distance, reach);
            Dispatch { ip, jump: None, table, stride, bound, mask, entry, multiplied }
        };
        if !matches!(instruction.flow_control(), FlowControl::Next | FlowControl::ConditionalBranch) {
            self.multiplied.clear();
        }
        let sum = self.sum(instruction).filter(|_| instruction.mnemonic() == Mnemonic::Mov);
        let bound = sum.and_then(|(register, _)| self.multiplied.get(&register).copied());
        if instruction.op0_kind() == OpKind::Register && !reads_only(instruction) {
            self.multiplied.remove(&written);
        }
        match instruction.mnemonic() {
            Mnemonic::Lea if instruction.is_ip_rel_memory_operand() => {
                self.leas.insert(written, instruction.ip_rel_memory_address());
                None
            }
            Mnemonic::Lea => {
                let index = multiplies(instruction, 4)?;
                self.multiplied.insert(written, checks.most(index));
                None
            }
            // `mov rbx, rdx` in front of a call keeps the address of the table.
            Mnemonic::Mov if instruction.op1_kind() == OpKind::Register && instruction.op0_register().is_gpr64() => {
                match self.leas.get(&instruction.op1_register()).copied() {
                    Some(address) => self.leas.insert(written, address),
                    None => self.leas.remove(&written),
                };
                None
            }
            Mnemonic::Mov => {
                let ((register, table), bound) = sum.zip(bound)?;
                Some(found(table, Reach { by: 4, stride: 4, bound, mask: u64::MAX }, Some((register, 4))))
            }
            Mnemonic::Movsxd if instruction.memory_index() != Register::None => {
                let base = *self.leas.get(&instruction.memory_base().full_register())?;
                let index = instruction.memory_index().full_register();
                let reach = checks.reach(index, instruction.memory_index_scale().into(), 4)?;
                let multiplied = (reach.by > 1).then_some((index, reach.by));
                Some(found(base, reach, multiplied))
            }
            _ => None,
        }
    }

    /// The two registers of the address `[rdx+rax]` of a 4-byte load, when one has the address of a table: the other
    /// one, and the table.
    fn sum(&self, ins: &Instruction) -> Option<(Register, u64)> {
        let loads =
            ins.op0_kind() == OpKind::Register && ins.op1_kind() == OpKind::Memory && ins.memory_size().size() == 4;
        let (base, index) = (ins.memory_base().full_register(), ins.memory_index().full_register());
        let plain = loads
            && ins.memory_index_scale() == 1
            && ins.memory_displacement64() == 0
            && !ins.is_ip_rel_memory_operand();
        let table = |at: Register, other: Register| {
            self.leas.get(&at).filter(|_| plain && other != Register::None).map(|&to| (other, to))
        };
        table(index, base).or_else(|| table(base, index))
    }
}

/// The registers that hold an entry loaded from a table, or a sum with it, up to the end of the
/// straight-line code, each with the number of its dispatch: only a jump to one goes through a table.
#[derive(Clone, Default)]
pub struct Loaded {
    registers: HashMap<Register, usize>,
    /// The registers that a jump through a table has left as they were, in the arms of it, with the address of the load.
    /// The code of an arm uses them for other values, too, so only another jump through one counts.
    pub left: HashMap<Register, u64>,
    /// The places on the stack where the code has put one: a loop can jump through `[rsp+0x20]` (#624).
    slots: HashMap<(Register, u64), usize>,
}

/// The place on the stack that `instruction` names.
fn slot(instruction: &Instruction) -> Option<(Register, u64)> {
    let named = (0..instruction.op_count()).any(|index| instruction.op_kind(index) == OpKind::Memory);
    let base = instruction.memory_base().full_register();
    let plain = named && instruction.memory_index() == Register::None && matches!(base, Register::RSP | Register::RBP);
    plain.then(|| (base, instruction.memory_displacement64()))
}

impl Loaded {
    /// What an arm of the jump through a table starts with; `loads` has the address of each dispatch.
    pub fn in_arm(&self, loads: &dyn Fn(usize) -> Option<u64>) -> Self {
        let mut left = self.left.clone();
        left.extend(self.registers.iter().filter_map(|(&register, &dispatch)| Some((register, loads(dispatch)?))));
        Self { left, ..Self::default() }
    }

    /// The load of the entry that `jump` takes again.
    pub fn taken_again(&self, jump: &Instruction) -> Option<u64> {
        let register = (jump.op0_kind() == OpKind::Register).then(|| jump.op0_register().full_register())?;
        self.left.get(&register).copied()
    }

    /// Adds what the code in front of a jump to here has loaded, but for the registers that are `changed` on the way
    /// from the code above.
    pub fn enter(&mut self, other: &Self, changed: &HashSet<Register>) {
        for (&register, &dispatch) in other.registers.iter().filter(|(register, _)| !changed.contains(register)) {
            self.registers.entry(register).or_insert(dispatch);
        }
        for (&register, &load) in other.left.iter().filter(|(register, _)| !changed.contains(register)) {
            self.left.entry(register).or_insert(load);
        }
    }

    pub fn taken_by(&self, jump: &Instruction) -> Option<usize> {
        if jump.op0_kind() == OpKind::Memory {
            return self.slots.get(&slot(jump)?).copied();
        }
        let register = (jump.op0_kind() == OpKind::Register).then(|| jump.op0_register().full_register())?;
        self.registers.get(&register).copied()
    }

    /// The dispatch whose entry `instruction` has just put in another register or added to.
    pub fn written_by(&self, instruction: &Instruction) -> Option<usize> {
        if instruction.mnemonic() == Mnemonic::Mov && instruction.op0_kind() == OpKind::Memory {
            return self.slots.get(&slot(instruction)?).copied();
        }
        let named = instruction.op_count() > 0 && instruction.op0_kind() == OpKind::Register;
        let written = match instruction.mnemonic() {
            Mnemonic::Cdqe => Register::RAX,
            _ => named.then(|| instruction.op0_register().full_register())?,
        };
        self.registers.get(&written).copied().filter(|_| !reads_only(instruction))
    }

    /// Follows `instruction`, which loads the entry of the dispatch `loads` when it is one.
    pub fn step(&mut self, instruction: &Instruction, loads: Option<usize>) {
        self.slots.retain(|&(base, _), _| !super::moves(instruction, base));
        // Behind a conditional jump the code runs on with what was loaded, and behind a call with what that gives back.
        if matches!(instruction.flow_control(), FlowControl::Call | FlowControl::IndirectCall) {
            self.registers.retain(|&register, _| super::is_kept_by_calls(register));
            self.left.retain(|&register, _| super::is_kept_by_calls(register));
            return;
        }
        if !matches!(instruction.flow_control(), FlowControl::Next | FlowControl::ConditionalBranch) {
            self.registers.clear();
            self.left.clear();
            return;
        }
        if instruction.op0_kind() == OpKind::Register && !reads_only(instruction) {
            self.left.remove(&instruction.op0_register().full_register());
        }
        // `xchg rbx, rax` and `mul rcx` write other registers, too.
        match instruction.mnemonic() {
            Mnemonic::Xchg | Mnemonic::Xadd => {
                self.left.remove(&instruction.op1_register().full_register());
            }
            Mnemonic::Mul | Mnemonic::Imul | Mnemonic::Div | Mnemonic::Idiv if instruction.op_count() == 1 => {
                self.left.retain(|register, _| !matches!(register, Register::RAX | Register::RDX));
            }
            Mnemonic::Cdqe | Mnemonic::Cwde => {
                self.left.remove(&Register::RAX);
            }
            Mnemonic::Cqo | Mnemonic::Cdq => {
                self.left.remove(&Register::RDX);
            }
            _ => {}
        }
        let held = |register: Register| self.registers.get(&register.full_register()).copied();
        if instruction.op0_kind() == OpKind::Memory && !reads_only(instruction) {
            let width = crate::abi::ptr_u64();
            let bytes = u64::try_from(instruction.memory_size().size()).unwrap_or(width);
            let whole = instruction.mnemonic() == Mnemonic::Mov && instruction.op1_kind() == OpKind::Register;
            let stored = held(instruction.op1_register()).filter(|_| whole && bytes == width);
            if let Some((base, at)) = slot(instruction) {
                let (at, end) = (at.cast_signed(), at.cast_signed().saturating_add_unsigned(bytes));
                let apart = |from: i64| from >= end || from.saturating_add_unsigned(width) <= at;
                self.slots.retain(|&(other, from), _| other != base || apart(from.cast_signed()));
                if let Some(dispatch) = stored {
                    self.slots.insert((base, at.cast_unsigned()), dispatch);
                }
            }
            return;
        }
        if instruction.op0_kind() != OpKind::Register || reads_only(instruction) {
            return;
        }
        let written = instruction.op0_register().full_register();
        let kept = match instruction.mnemonic() {
            Mnemonic::Add if instruction.op1_kind() == OpKind::Register => {
                held(written).or_else(|| held(instruction.op1_register()))
            }
            Mnemonic::Add => held(written),
            Mnemonic::Mov if instruction.op1_kind() == OpKind::Register => held(instruction.op1_register()),
            Mnemonic::Mov => slot(instruction).and_then(|place| self.slots.get(&place).copied()),
            Mnemonic::Lea => held(instruction.memory_base()).or_else(|| held(instruction.memory_index())),
            _ => None,
        };
        match loads.or(kept) {
            Some(dispatch) => self.registers.insert(written, dispatch),
            None => self.registers.remove(&written),
        };
    }
}

/// Whether `instruction` leaves its first operand alone.
pub fn reads_only(instruction: &Instruction) -> bool {
    matches!(instruction.mnemonic(), Mnemonic::Cmp | Mnemonic::Test | Mnemonic::Push | Mnemonic::Bt)
}
