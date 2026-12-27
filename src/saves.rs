/*
 * XRef — the registers that a function keeps for its caller (#493, #498, #500)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! The instructions that only keep a register for the caller: a `push` or a `mov` to the stack at the
//! start and the `pop` or `mov` that gives the value back before the function ends. They are no
//! statements, and what they push is no argument (#493, #498, #500).

use std::collections::{HashMap, HashSet};

use iced_x86::{FlowControl, Instruction, InstructionInfoFactory, Mnemonic, OpAccess, OpKind, Register};

use crate::expr::{ABI_ARGS, CALLEE_SAVED};
use crate::ssa_cfg::gpr_idx;

/// The place of a `mov` on the stack: the register it goes through and the distance from it.
type Place = (Register, i64);

fn stack_place(ins: &Instruction, copies: &[Register]) -> Option<Place> {
    let base = ins.memory_base().full_register();
    let on_stack = matches!(base, Register::RSP | Register::RBP) || copies.contains(&base);
    (on_stack && ins.memory_index() == Register::None && ins.segment_prefix() == Register::None)
        .then(|| (base, ins.memory_displacement64().cast_signed()))
}

/// Whether `ins` is a `mov` between operands of these kinds.
fn moves(ins: &Instruction, to: OpKind, from: OpKind) -> bool {
    ins.mnemonic() == Mnemonic::Mov && ins.op0_kind() == to && ins.op1_kind() == from
}

/// Whether `register` has the width of a pointer.
fn is_whole(register: Register) -> bool {
    i64::try_from(register.size()) == Ok(crate::abi::ptr())
}

/// The register of `push reg` or `pop reg`.
fn whole(ins: &Instruction, mnemonic: Mnemonic) -> Option<Register> {
    (ins.mnemonic() == mnemonic && ins.op0_kind() == OpKind::Register).then(|| ins.op0_register().full_register())
}

/// The register that `ins` loads from the stack.
fn restored(ins: &Instruction, copies: &[Register]) -> Option<(Register, Option<Place>)> {
    if let Some(register) = whole(ins, Mnemonic::Pop) {
        return Some((register, None));
    }
    let place = moves(ins, OpKind::Register, OpKind::Memory).then(|| stack_place(ins, copies)).flatten()?;
    is_whole(ins.op0_register()).then_some(())?;
    Some((ins.op0_register().full_register(), Some(place)))
}

/// The registers that `ins` may write, as `GPRS` bits.
pub fn written(factory: &mut InstructionInfoFactory, ins: &Instruction) -> u16 {
    let writes = |access| !matches!(access, OpAccess::Read | OpAccess::CondRead | OpAccess::NoMemAccess);
    let used = factory.info(ins).used_registers().iter().filter(|used| writes(used.access()));
    used.filter_map(|used| gpr_idx(used.register())).fold(0, |mask, bit| mask | (1 << bit))
}

/// The restores in front of a `ret`: the instruction and its place for each register.
type End = HashMap<Register, (usize, Option<Place>)>;

/// How far in front of a `ret` a restore can stand.
const EPILOGUE: usize = 24;

/// The last loads from the stack before `ret` that nothing uses until then: what stands in a register at
/// the end is the caller's.
fn end(factory: &mut InstructionInfoFactory, insns: &[Instruction], ret: usize, copies: &[Register]) -> End {
    let mut found = End::new();
    let mut used = 0u16;
    for index in (ret.saturating_sub(EPILOGUE)..ret).rev() {
        let ins = &insns[index];
        if ins.flow_control() != FlowControl::Next {
            break;
        }
        let bits = |register: Register| gpr_idx(register).map_or(0, |bit| 1 << bit);
        if let Some((register, place)) = restored(ins, copies).filter(|&(register, _)| used & bits(register) == 0) {
            found.insert(register, (index, place));
        }
        let info = factory.info(ins);
        used |= info.used_registers().iter().fold(0, |mask, used| mask | bits(used.register()));
    }
    found
}

/// Whether `ins` puts `rsp`, or a place on the stack, into a register.
fn copies_rsp(ins: &Instruction) -> bool {
    let lea = ins.mnemonic() == Mnemonic::Lea
        && ins.memory_base().full_register() == Register::RSP
        && ins.memory_index() == Register::None;
    lea || (moves(ins, OpKind::Register, OpKind::Register) && ins.op1_register().full_register() == Register::RSP)
}

/// Whether `ins` leaves the function `insns` with a jump, as far as its own instructions show.
fn jumps_out(insns: &[Instruction], ins: &Instruction) -> bool {
    let inside = |to: u64| {
        insns.first().is_some_and(|first| to >= first.ip()) && insns.last().is_some_and(|last| to <= last.ip())
    };
    match ins.flow_control() {
        FlowControl::IndirectBranch => true,
        FlowControl::UnconditionalBranch => crate::scan::branch_target(ins).is_some_and(|to| !inside(to)),
        _ => false,
    }
}

/// The addresses of the saves and of the restores in the function `insns`.
pub fn of(insns: &[Instruction]) -> HashSet<u64> {
    let mut factory = InstructionInfoFactory::new();
    // The registers that no longer hold the caller's value, and those that hold a place on the stack.
    let (mut changed, mut copies): (u16, Vec<Register>) = (0, Vec::new());
    let mut kept: HashMap<Register, (usize, Option<Place>)> = HashMap::new();
    // The restores before each `ret`, and before each jump to another function.
    let (mut ends, mut jumps): (Vec<End>, Vec<End>) = (Vec::new(), Vec::new());
    let volatile = crate::ssa_cfg::scratch_mask();
    for (index, ins) in insns.iter().enumerate() {
        let untouched = |register: Register| gpr_idx(register).is_some_and(|bit| changed & (1 << bit) == 0);
        let stored = whole(ins, Mnemonic::Push).map(|register| (register, None)).or_else(|| {
            let moved = moves(ins, OpKind::Memory, OpKind::Register) && ins.op1_register().is_gpr();
            let place = moved.then(|| stack_place(ins, &copies)).flatten()?;
            is_whole(ins.op1_register()).then(|| (ins.op1_register().full_register(), Some(place)))
        });
        if let Some((register, place)) = stored.filter(|&(register, _)| untouched(register)) {
            kept.entry(register).or_insert((index, place));
        }
        if ins.flow_control() == FlowControl::Return {
            ends.push(end(&mut factory, insns, index, &copies));
        } else if jumps_out(insns, ins) {
            jumps.push(end(&mut factory, insns, index, &copies));
        }
        let calls = matches!(ins.flow_control(), FlowControl::Call | FlowControl::IndirectCall);
        let writes = if calls { volatile } else { written(&mut factory, ins) };
        copies.retain(|&copy| gpr_idx(copy).is_some_and(|bit| writes & (1 << bit) == 0));
        if copies_rsp(ins) && ins.op0_register().full_register() != Register::RSP {
            copies.push(ins.op0_register().full_register());
        }
        // A `pop` gives the caller's value back.
        changed |= if whole(ins, Mnemonic::Pop).is_some() { 0 } else { writes };
    }
    let mut found = HashSet::new();
    for (register, (index, place)) in kept {
        // Another base can name the same place: `[rsp+0x30]` after `mov [rax+8], rbx`.
        let gives_back = |end: &End| end.get(&register).is_some_and(|(_, at)| place.is_some() == at.is_some());
        let is_save = if CALLEE_SAVED.contains(&register) {
            // What stands in the register at the end is the caller's value again.
            let ends_nowhere = place.is_some() && ends.is_empty() && jumps.is_empty();
            ends_nowhere || ends.iter().chain(&jumps).any(gives_back)
        } else {
            // An argument that is passed on or kept in a local is no save, and 32-bit code takes its
            // arguments away with such a `pop`.
            let same = |end: &End| end.get(&register).is_some_and(|(_, at)| *at == place);
            let scratch = place.is_none() || !ABI_ARGS.contains(&register);
            scratch && crate::abi::ptr() == 8 && !ends.is_empty() && ends.iter().all(same)
        };
        if is_save {
            found.insert(insns[index].ip());
            let restores = ends.iter().chain(&jumps).filter(|end| gives_back(end)).filter_map(|end| end.get(&register));
            found.extend(restores.map(|&(at, _)| insns[at].ip()));
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::of;

    fn saves(bytes: &[u8]) -> Vec<u64> {
        let insns: Vec<_> = crate::scan::decoder(bytes, 0x1000).into_iter().collect();
        let mut saves: Vec<u64> = of(&insns).into_iter().collect();
        saves.sort_unstable();
        saves
    }

    #[test]
    fn a_save_gives_the_register_back_before_every_return() {
        // push rdi; push rbx; mov rbx, rdi; call; pop rbx; pop rdi; ret
        let both = [0x57, 0x53, 0x48, 0x89, 0xfb, 0xe8, 0, 0, 0, 0, 0x5b, 0x5f, 0xc3];
        assert_eq!(saves(&both), [0x1000, 0x1001, 0x100a, 0x100b]);
        // push rdi; call; pop rcx; ret: an argument or an alignment
        assert_eq!(saves(&[0x57, 0xe8, 0, 0, 0, 0, 0x59, 0xc3]), [0_u64; 0]);
        // sub rsp, 24; mov [rsp+8], rbx; mov rbx, rdi; mov rbx, [rsp+8]; add rsp, 24; ret
        let moved = [
            0x48, 0x83, 0xec, 0x18, 0x48, 0x89, 0x5c, 0x24, 0x08, 0x48, 0x89, 0xfb, 0x48, 0x8b, 0x5c, 0x24, 0x08, 0x48,
            0x83, 0xc4, 0x18, 0xc3,
        ];
        assert_eq!(saves(&moved), [0x1004, 0x100c]);
        // mov [rsp+8], rbx; ret: nothing gives the value back. mov ebx, [rsp+8] gives a half of it
        assert_eq!(saves(&[0x48, 0x89, 0x5c, 0x24, 0x08, 0xc3]), [0_u64; 0]);
        let half = [0x48, 0x89, 0x5c, 0x24, 0x08, 0x48, 0x89, 0xfb, 0x8b, 0x5c, 0x24, 0x08, 0xc3];
        assert_eq!(saves(&half), [0_u64; 0]);
        // mov rax, rsp; mov rax, rdi; mov [rax+8], rbx; mov rbx, [rsp+8]; ret: rax is no copy any more
        let other = [0x48, 0x89, 0xe0, 0x48, 0x89, 0xf8, 0x48, 0x89, 0x58, 0x08, 0x48, 0x8b, 0x5c, 0x24, 0x08, 0xc3];
        assert_eq!(saves(&other), [0_u64; 0]);
        // mov [rsp+8], rbx; mov rbx, rdi; lea r11, [rsp]; mov rbx, [r11+8]; ret
        let windows =
            [0x48, 0x89, 0x5c, 0x24, 0x08, 0x48, 0x89, 0xfb, 0x4c, 0x8d, 0x1c, 0x24, 0x49, 0x8b, 0x5b, 0x08, 0xc3];
        assert_eq!(saves(&windows), [0x1000, 0x100c]);
        // mov rbx, rdi; push rbx; call; pop rbx; ret: the pushed value is the function's own
        assert_eq!(saves(&[0x48, 0x89, 0xfb, 0x53, 0xe8, 0, 0, 0, 0, 0x5b, 0xc3]), [0_u64; 0]);
    }
}
