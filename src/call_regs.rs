/*
 * XRef — the argument registers of a call whose callee is not known (#484)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Which registers hold the arguments of a call through a pointer or to another library. The
//! convention fills them in order, so a register set for the call has arguments in all registers before
//! it. One of those that nothing has written since the entry still holds the function's own parameter.

use std::collections::HashMap;
use std::ops::Range;

use iced_x86::{FlowControl, Instruction, InstructionInfoFactory, Mnemonic, OpAccess, OpKind, Register};

use crate::expr::{ABI_ARGS, CALLEE_SAVED};
use crate::image::{Image, Slot};

fn bit(reg: Register) -> u8 {
    ABI_ARGS.iter().position(|&arg| arg == reg.full_register()).map_or(0, |at| 1 << at)
}

/// The function of this file that the call `ins` runs, when that is known and it is no stub of an import.
pub fn code_of(image: &Image, ins: &Instruction) -> Option<Range<u64>> {
    let target = crate::graph::call_target(image, ins)?;
    let code = image.function_at(target).filter(|code| code.start == target)?;
    crate::runtime::plt_import(image, target).is_none().then_some(code)
}

/// The functions of other libraries that the calls of a function reach.
pub struct Imports<'a> {
    image: &'a Image,
    /// Registers that hold the address of one through the whole function: `mov r15, [free]; call r15`.
    held: Vec<(Register, &'a str)>,
}

impl<'a> Imports<'a> {
    pub fn new(image: &'a Image, insns: &[Instruction]) -> Self {
        let callee = |ins: &Instruction| {
            let register = ins.flow_control() == FlowControl::IndirectCall && ins.op0_kind() == OpKind::Register;
            register.then(|| ins.op0_register().full_register()).filter(|reg| CALLEE_SAVED.contains(reg))
        };
        let mut registers: Vec<Register> = insns.iter().filter_map(callee).collect();
        registers.sort_unstable();
        registers.dedup();
        let held = |reg: Register| {
            let mut name = None;
            for ins in insns.iter().filter(|ins| ins.op0_kind() == OpKind::Register) {
                let writes = ins.op0_register().full_register() == reg
                    && !matches!(ins.mnemonic(), Mnemonic::Push | Mnemonic::Pop | Mnemonic::Cmp | Mnemonic::Test)
                    && !matches!(ins.flow_control(), FlowControl::IndirectCall | FlowControl::IndirectBranch);
                if !writes {
                    continue;
                }
                let loaded = (ins.mnemonic() == Mnemonic::Mov).then(|| Self::slot(image, ins)).flatten()?;
                if name.is_some_and(|name| name != loaded) {
                    return None;
                }
                name = Some(loaded);
            }
            Some((reg, name?))
        };
        Self { image, held: registers.into_iter().filter_map(held).collect() }
    }

    fn slot(image: &'a Image, ins: &Instruction) -> Option<&'a str> {
        let slot = ins.is_ip_rel_memory_operand().then(|| image.slot(ins.ip_rel_memory_address())).flatten()?;
        if let Slot::Import(name) = slot { Some(name) } else { None }
    }

    /// The name of the import that the call `ins` runs.
    pub fn name(&self, ins: &Instruction) -> Option<&'a str> {
        if let Some(target) = crate::graph::call_target(self.image, ins) {
            return crate::runtime::plt_import(self.image, target);
        }
        Self::slot(self.image, ins).or_else(|| {
            let register = (ins.op0_kind() == OpKind::Register).then(|| ins.op0_register().full_register())?;
            self.held.iter().find(|(held, _)| *held == register).map(|&(_, name)| name)
        })
    }

    /// Whether nothing tells the arguments of the call `ins`: neither the code of its callee nor its name.
    pub fn is_unknown(&self, ins: &Instruction) -> bool {
        let name = self.name(ins).map(|name| crate::sig::import_arity(name).is_none());
        name.unwrap_or_else(|| crate::graph::call_target(self.image, ins).is_none())
    }
}

/// What the argument registers hold at a call.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AtCall {
    /// Values that were set on every way to the call and not read since.
    pub set: u8,
    /// Parameters that the function passes on, for a callee that is not known.
    pub passed: u8,
    /// The register that the call reads its target from, when the code has loaded it for that alone: the
    /// address of a table (#528).
    pub table: u8,
}

/// The argument registers at each call in `calls`.
pub fn at_calls(
    insns: &[Instruction],
    blocks: &[Range<usize>],
    succs: &[Vec<usize>],
    calls: &[usize],
) -> HashMap<usize, AtCall> {
    let mut found = HashMap::new();
    if calls.is_empty() {
        return found;
    }
    let mut factory = InstructionInfoFactory::new();
    // The registers that are set, and those of them that a load from memory has set.
    let (mut entry, mut queue) = (vec![None::<(u8, u8)>; blocks.len()], vec![0]);
    entry[0] = Some((0, 0));
    while let Some(block) = queue.pop() {
        let (mut set, mut loaded) = entry[block].unwrap_or_default();
        for index in blocks[block].clone() {
            let ins = &insns[index];
            if calls.binary_search(&index).is_ok() {
                let passed = passed_on(ins, &insns[blocks[block].start..index], set);
                // A class method gets the table itself as its first argument.
                let table = target(ins).filter(|&from| from != ABI_ARGS[0]).map_or(0, bit) & loaded;
                found.insert(index, AtCall { set, passed, table });
            }
            let calls = matches!(ins.flow_control(), FlowControl::Call | FlowControl::IndirectCall);
            set = if calls { 0 } else { step(&mut factory, ins, set) };
            let loads = ins.mnemonic() == Mnemonic::Mov && ins.op1_kind() == OpKind::Memory;
            let named = if ins.op0_kind() == OpKind::Register { bit(ins.op0_register()) } else { 0 };
            loaded = set & if loads { loaded | named } else { loaded & !named };
        }
        for &next in &succs[block] {
            // A register that only one of the ways sets is left over from something else.
            let (a, b) = entry[next].unwrap_or((set, loaded));
            let both = (a & set, b & loaded);
            if entry[next] != Some(both) {
                entry[next] = Some(both);
                queue.push(next);
            }
        }
    }
    found
}

/// The argument registers that hold a value set for the next call: written by an instruction that names
/// them as its destination, and not read since. A register that is computed with is no argument yet.
fn step(factory: &mut InstructionInfoFactory, ins: &Instruction, set: u8) -> u8 {
    let (mut read, mut written) = (0, 0);
    for used in factory.info(ins).used_registers() {
        match used.access() {
            OpAccess::Read | OpAccess::CondRead => read |= bit(used.register()),
            OpAccess::Write | OpAccess::CondWrite => written |= bit(used.register()),
            OpAccess::ReadWrite | OpAccess::ReadCondWrite => {
                (read, written) = (read | bit(used.register()), written | bit(used.register()));
            }
            _ => {}
        }
    }
    let named = if ins.op0_kind() == OpKind::Register { bit(ins.op0_register()) } else { 0 };
    (set & !read & !written) | (named & written)
}

/// The register that a call through a pointer reads its target from.
fn target(ins: &Instruction) -> Option<Register> {
    match ins.op0_kind() {
        OpKind::Register => Some(ins.op0_register().full_register()),
        OpKind::Memory if ins.memory_base() != Register::None => Some(ins.memory_base().full_register()),
        _ => None,
    }
}

/// The registers that hold parameters the function passes on when it makes the call `ins` with the
/// registers `set`: all before the last of them. `before` are the instructions in front of the call.
fn passed_on(ins: &Instruction, before: &[Instruction], set: u8) -> u8 {
    if crate::abi::ptr() == 4 {
        return 0;
    }
    let from = target(ins);
    let set = set & !from.map_or(0, bit);
    let below = if set == 0 { 0 } else { (1u8 << set.ilog2()) - 1 };
    let object = bit(ABI_ARGS[0]);
    let through_object = from.is_some_and(|from| from != ABI_ARGS[0] && comes_from_object(from, ins, before));
    below | if through_object { object } else { 0 }
}

/// Whether the target of a call was read from a table that the first parameter points to, as in
/// `mov rax, [rdi]; call [rax+8]`: the object is still in its register.
fn comes_from_object(mut from: Register, ins: &Instruction, before: &[Instruction]) -> bool {
    // `jmp rax` needs one load more: the function out of the table.
    let mut loads = u8::from(ins.op0_kind() == OpKind::Memory);
    for ins in before.iter().rev() {
        if ins.flow_control() != FlowControl::Next {
            return false;
        }
        if ins.op0_kind() != OpKind::Register || ins.op0_register().full_register() != from {
            continue;
        }
        let plain =
            ins.mnemonic() == Mnemonic::Mov && ins.op1_kind() == OpKind::Memory && ins.memory_index() == Register::None;
        if !plain {
            return false;
        }
        (from, loads) = (ins.memory_base().full_register(), loads + 1);
        if from == ABI_ARGS[0] {
            return loads >= 2;
        }
    }
    false
}

/// The registers `regs` of a call whose arguments nothing else tells, without what stands behind a place
/// that nothing fills: `rcx` without `rdx` is left over from something else, and no argument moves to
/// another place. `other` are places that a number in an xmm register fills (Windows x64).
pub fn in_a_row(regs: &[Register], other: u8) -> Vec<Register> {
    let has = |place: usize| other & (1 << place) != 0;
    let filled = |&(place, reg): &(usize, &Register)| regs.contains(reg) || has(place);
    let row = ABI_ARGS.iter().enumerate().take_while(filled);
    row.filter(|(_, reg)| regs.contains(reg)).map(|(_, &reg)| reg).collect()
}

#[cfg(test)]
mod tests {
    use iced_x86::{Instruction, InstructionInfoFactory};

    fn passed_on(bytes: &[u8]) -> u8 {
        let insns: Vec<Instruction> = crate::scan::decoder(bytes, 0x1000).into_iter().collect();
        let (call, before) = insns.split_last().unwrap_or_else(|| panic!("no call"));
        let mut factory = InstructionInfoFactory::new();
        let set = before.iter().fold(0, |set, ins| super::step(&mut factory, ins, set));
        super::passed_on(call, before, set)
    }

    #[test]
    fn a_register_set_for_a_call_has_arguments_before_it() {
        // mov rax, [rdi]; mov edx, 8; call [rax+8]
        assert_eq!(passed_on(&[0x48, 0x8b, 0x07, 0xba, 8, 0, 0, 0, 0xff, 0x50, 0x08]), 0b11);
        // mov rax, [rdi]; call [rax], and the same with mov rax, [rax]; jmp rax
        assert_eq!(passed_on(&[0x48, 0x8b, 0x07, 0xff, 0x10]), 1);
        assert_eq!(passed_on(&[0x48, 0x8b, 0x07, 0x48, 0x8b, 0x00, 0xff, 0xe0]), 1);
        // mov rax, [rdi]; call rax: a function that the object holds
        assert_eq!(passed_on(&[0x48, 0x8b, 0x07, 0xff, 0xd0]), 0);
        // mov ecx, [rdi+8]; test ecx, ecx; call rax: the register was only looked at
        assert_eq!(passed_on(&[0x8b, 0x4f, 0x08, 0x85, 0xc9, 0xff, 0xd0]), 0);
        // mov eax, esi; cdq; idiv ecx; call rax: the remainder is left over
        assert_eq!(passed_on(&[0x89, 0xf0, 0x99, 0xf7, 0xf9, 0xff, 0xd0]), 0);
    }
}
