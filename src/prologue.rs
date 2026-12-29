/*
 * xref — Ultra blazing fast cross-references of an x86-64 ELF binary
 * Copyright (c) 2026 Alexander Panasenko
 *
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! How far a function's prologue moves `rsp`: the saves of callee-saved registers and the allocation
//! of the frame. Starting with v0.14.6 other instructions may stand between them, as GCC orders
//! them, and the frame may be opened with `lea rsp, [rsp-N]`, as Free Pascal does (#457).

use std::collections::HashSet;

use iced_x86::{FlowControl, Instruction, Mnemonic, OpKind, Register};

use crate::abi::{CALLEE_SAVED, ptr};
use crate::scan::immediates;

/// How many instructions of the first block can belong to the prologue.
const MOST: usize = 64;

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Prologue {
    /// `rsp` after the prologue, from its value at the entry.
    pub frame_sp: i64,
    /// `rsp` at `mov rbp, rsp`, from its value at the entry.
    pub rbp_sp: Option<i64>,
    /// The saves of registers for the caller, wherever they stand, and their restores.
    pub saves: HashSet<u64>,
}

/// How far `ins` moves `rsp` by a constant: `sub`, `add` and `lea rsp, [rsp+N]`.
pub fn moved(ins: &Instruction) -> Option<i64> {
    if ins.op0_kind() != OpKind::Register || ins.op0_register().full_register() != Register::RSP {
        return None;
    }
    match ins.mnemonic() {
        Mnemonic::Sub => immediates(ins).next().map(|value| -value.cast_signed()),
        Mnemonic::Add => immediates(ins).next().map(u64::cast_signed),
        Mnemonic::Lea if ins.memory_base().full_register() == Register::RSP && ins.memory_index() == Register::None => {
            // A 32-bit address is not sign-extended.
            Some(if ptr() == 4 {
                i64::from(ins.memory_displacement32().cast_signed())
            } else {
                ins.memory_displacement64().cast_signed()
            })
        }
        _ => None,
    }
}

/// `or qword ptr [rsp], 0`: GCC touches each page of a large frame.
fn probes(ins: &Instruction) -> bool {
    ins.mnemonic() == Mnemonic::Or
        && ins.op0_kind() == OpKind::Memory
        && ins.memory_base().full_register() == Register::RSP
        && immediates(ins).next() == Some(0)
}

impl Prologue {
    pub fn read(insns: &[Instruction]) -> Self {
        let mut found = Self { saves: crate::saves::of(insns), ..Self::default() };
        let (mut sp, mut gap) = (0, false);
        // The registers whose value is no longer the caller's, or is saved already: a push of one
        // passes an argument.
        let mut taken: Vec<Register> = Vec::new();
        for (index, ins) in insns.iter().enumerate().take(MOST) {
            let dst = (ins.op0_kind() == OpKind::Register).then(|| ins.op0_register().full_register());
            match ins.mnemonic() {
                Mnemonic::Endbr64 | Mnemonic::Nop => {}
                Mnemonic::Push => {
                    let saved = dst.is_some_and(|reg| {
                        found.saves.contains(&ins.ip())
                            || (CALLEE_SAVED.contains(&reg) && !taken.contains(&reg))
                            || (reg == Register::RAX && !gap)
                    });
                    if !saved {
                        break;
                    }
                    sp -= ptr();
                    taken.extend(dst.filter(|&reg| reg != Register::RAX));
                    found.saves.insert(ins.ip());
                }
                Mnemonic::Mov if dst == Some(Register::RBP) && ins.op1_register().full_register() == Register::RSP => {
                    found.rbp_sp = Some(sp);
                    taken.push(Register::RBP);
                }
                _ if dst == Some(Register::RSP) => {
                    let Some(by) = moved(ins).filter(|&by| by < 0) else { break };
                    sp += by;
                    if insns.get(index + 1).is_some_and(probes) {
                        continue;
                    }
                    break;
                }
                _ if ins.flow_control() != FlowControl::Next || ins.mnemonic() == Mnemonic::Pop => break,
                _ => {
                    gap |= !probes(ins);
                    taken.extend(dst.filter(|_| !matches!(ins.mnemonic(), Mnemonic::Cmp | Mnemonic::Test)));
                }
            }
        }
        found.frame_sp = sp;
        found.rbp_sp = found.rbp_sp.or_else(|| late_frame(insns));
        found
    }
}

/// `rsp` at the only `mov rbp, rsp`, when the function saves `rbp` behind a branch: `cmp ...; jbe L; push rbp; mov
/// rbp, rsp`. GCC leaves the frame to the way that needs it.
fn late_frame(insns: &[Instruction]) -> Option<i64> {
    let is = |ins: &Instruction, reg: Register| ins.op0_register().full_register() == reg;
    let sets = |ins: &Instruction| {
        let copies = ins.mnemonic() == Mnemonic::Mov && ins.op1_register().full_register() == Register::RSP;
        copies && ins.op0_kind() == OpKind::Register && is(ins, Register::RBP)
    };
    let mut frames = insns.iter().enumerate().filter(|(_, ins)| sets(ins)).map(|(index, _)| index);
    let set = frames.next().filter(|_| frames.next().is_none())?;
    let pushes = |ins: &Instruction| ins.mnemonic() == Mnemonic::Push && ins.op0_kind() == OpKind::Register;
    // Others can stand between the push and the `mov`.
    let runs = |ins: &&Instruction| {
        pushes(ins)
            || ins.flow_control() == FlowControl::Next && ins.stack_pointer_increment() == 0 && !is(ins, Register::RSP)
    };
    let run = insns[..set].iter().rev().take_while(runs).count();
    let count = insns[set - run..set].iter().filter(|ins| pushes(ins)).count();
    let first = insns[set - run..set].iter().position(pushes).map_or(set, |at| set - run + at);
    let last = insns[first..set].iter().rfind(|ins| pushes(ins));
    let saves = last.is_some_and(|ins| is(ins, Register::RBP));
    let untouched = insns[..first].iter().all(|ins| {
        ins.stack_pointer_increment() == 0 && !(ins.op0_kind() == OpKind::Register && is(ins, Register::RSP))
            || matches!(ins.flow_control(), FlowControl::Return | FlowControl::Call | FlowControl::IndirectCall)
    });
    let mut factory = iced_x86::InstructionInfoFactory::new();
    let mut keeps = |ins: &Instruction| {
        let writes = factory.info(ins).used_registers().iter().any(|used| {
            used.register().full_register() == Register::RBP
                && !matches!(used.access(), iced_x86::OpAccess::Read | iced_x86::OpAccess::CondRead)
        });
        !writes || matches!(ins.mnemonic(), Mnemonic::Pop | Mnemonic::Leave)
    };
    let others = insns.iter().enumerate().filter(|(index, _)| *index != set);
    let kept = saves && untouched && others.map(|(_, ins)| ins).all(&mut keeps);
    kept.then(|| -ptr() * i64::try_from(count).unwrap_or(0))
}

#[cfg(test)]
mod tests {
    use super::Prologue;

    fn read(bytes: &[u8]) -> Prologue {
        Prologue::read(&crate::scan::decoder(bytes, 0x1000).into_iter().collect::<Vec<_>>())
    }

    #[test]
    fn other_instructions_can_stand_between_the_pushes_and_the_allocation() {
        // push r12; push rbp; mov rbp, rdx; push rbx; mov rbx, [rsp+0x20]; sub rsp, 0x20; call
        let gcc = read(&[
            0x41, 0x54, 0x55, 0x48, 0x89, 0xd5, 0x53, 0x48, 0x8b, 0x5c, 0x24, 0x20, 0x48, 0x83, 0xec, 0x20, 0xe8, 0, 0,
            0, 0,
        ]);
        assert_eq!(gcc.frame_sp, -0x38);
        // push rbx; lea rsp, [rsp-0x60]; mov rbx, rsi
        let lea = read(&[0x53, 0x48, 0x8d, 0x64, 0x24, 0xa0, 0x48, 0x89, 0xf3]);
        assert_eq!(lea.frame_sp, -0x68);
        // push rbx; mov rbx, rdi; push rbx; call: the second push passes an argument
        let passed = read(&[0x53, 0x48, 0x89, 0xfb, 0x53, 0xe8, 0, 0, 0, 0]);
        assert_eq!(passed.frame_sp, -8);
        // push rbp; mov rbp, rsp; push rbx; sub rsp, 0x18
        let framed = read(&[0x55, 0x48, 0x89, 0xe5, 0x53, 0x48, 0x83, 0xec, 0x18]);
        assert_eq!((framed.frame_sp, framed.rbp_sp), (-0x28, Some(-8)));
        // push r12; push rbp; mov rbp, rsp
        assert_eq!(read(&[0x41, 0x54, 0x55, 0x48, 0x89, 0xe5]).rbp_sp, Some(-0x10));
        // sub rsp, 0x1000; or qword ptr [rsp], 0; sub rsp, 0x48; test edi, edi
        let probed =
            read(&[0x48, 0x81, 0xec, 0, 0x10, 0, 0, 0x48, 0x83, 0x0c, 0x24, 0, 0x48, 0x83, 0xec, 0x48, 0x85, 0xff]);
        assert_eq!(probed.frame_sp, -0x1048);
        // test rdi, rdi; je: nothing is saved before the branch
        assert_eq!(read(&[0x48, 0x85, 0xff, 0x74, 0x10, 0x53]), Prologue::default());
    }
}
