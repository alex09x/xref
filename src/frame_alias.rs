/*
 * XRef — a frame pointer set from rsp after the frame is allocated, read as rsp (#338)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Windows x64 code from Delphi (and some other compilers) allocates its frame first and then
//! points `rbp` at it: `push rbp; push rdi; sub rsp, 0x898; mov rbp, rsp`. Every local is then
//! `[rbp+N]`, which is `[rsp+N]` as long as `rsp` stays. The analyses behind the pseudo-C read
//! locals through `rsp` and a frame pointer set before the allocation, so the instructions they
//! read have such a function's `rbp` bases turned into `rsp`; the listing keeps the real ones.

use iced_x86::{Instruction, Mnemonic, OpKind, Register};

/// Reads `[rax+N]` as `[rsp+N]` behind `mov rax, rsp`, as far as both stay in a straight run of code: clang
/// stores the stack arguments of a call this way without optimization.
fn copies(insns: &mut [Instruction]) {
    let is_copy =
        |ins: &Instruction| ins.mnemonic() == Mnemonic::Mov && ins.op1_register().full_register() == Register::RSP;
    if !insns.iter().any(is_copy) {
        return;
    }
    let targets: std::collections::HashSet<u64> = insns.iter().filter_map(crate::scan::branch_target).collect();
    let mut factory = iced_x86::InstructionInfoFactory::new();
    for set in 0..insns.len() {
        let copy = insns[set].op0_register();
        let copies = is_copy(&insns[set])
            && insns[set].op0_kind() == OpKind::Register
            && copy.size() == insns[set].op1_register().size()
            && copy.full_register() != Register::RBP;
        if !copies {
            continue;
        }
        let stack = insns[set].op1_register();
        for ins in &mut insns[set + 1..] {
            // Another way leads here, or `pop [rax]` counts from the pointer that it has moved.
            if targets.contains(&ins.ip()) || ins.mnemonic() == Mnemonic::Pop {
                break;
            }
            if ins.memory_base() == copy && ins.memory_index() != copy {
                ins.set_memory_base(stack);
            }
            let writes = factory.info(ins).used_registers().iter().any(|used| {
                [copy, stack].iter().any(|reg| reg.full_register() == used.register().full_register())
                    && !matches!(used.access(), iced_x86::OpAccess::Read | iced_x86::OpAccess::CondRead)
            });
            if writes || ins.flow_control() != iced_x86::FlowControl::Next {
                break;
            }
        }
    }
}

/// `insns` (a function's, from its start) with `[rbp+N]` read as `[rsp+N]` when the prologue sets
/// `rbp` from `rsp` right after allocating the frame and nothing after it but the epilogue's `pop`
/// writes `rbp` or moves `rsp`.
pub fn canonical(insns: &mut [Instruction]) {
    copies(insns);
    let Some(set) = frame_set(insns) else { return };
    let mut factory = iced_x86::InstructionInfoFactory::new();
    // Only the epilogue may write rbp (`pop rbp`) or move rsp (`lea rsp, [rbp+N]`, `add rsp, N`,
    // the pops); a function that does it elsewhere keeps its instructions.
    let epilogue = |ins: &Instruction| {
        matches!(ins.mnemonic(), Mnemonic::Pop | Mnemonic::Ret)
            || (matches!(ins.mnemonic(), Mnemonic::Lea | Mnemonic::Add) && ins.op0_register() == Register::RSP)
    };
    for ins in &insns[set + 1..] {
        if epilogue(ins) || ins.mnemonic() == Mnemonic::Call {
            continue;
        }
        let writes = factory.info(ins).used_registers().iter().any(|used| {
            matches!(used.register().full_register(), Register::RBP | Register::RSP)
                && matches!(
                    used.access(),
                    iced_x86::OpAccess::Write
                        | iced_x86::OpAccess::ReadWrite
                        | iced_x86::OpAccess::CondWrite
                        | iced_x86::OpAccess::ReadCondWrite
                )
        });
        if writes {
            return;
        }
    }
    for ins in &mut insns[set + 1..] {
        if ins.memory_base() == Register::RBP && !epilogue(ins) {
            ins.set_memory_base(Register::RSP);
        }
    }
}

/// The index of `mov rbp, rsp` when it follows the prologue's pushes and `sub rsp, N`.
fn frame_set(insns: &[Instruction]) -> Option<usize> {
    let mut index = 0;
    let at = |index: usize| insns.get(index);
    while at(index).is_some_and(|ins| matches!(ins.mnemonic(), Mnemonic::Nop | Mnemonic::Endbr64)) {
        index += 1;
    }
    while at(index).is_some_and(|ins| ins.mnemonic() == Mnemonic::Push && ins.op0_kind() == OpKind::Register) {
        index += 1;
    }
    let sub = at(index)?;
    if sub.mnemonic() != Mnemonic::Sub || sub.op0_register() != Register::RSP {
        return None;
    }
    let mov = at(index + 1)?;
    (mov.mnemonic() == Mnemonic::Mov && mov.op0_register() == Register::RBP && mov.op1_register() == Register::RSP)
        .then_some(index + 1)
}

#[cfg(test)]
mod tests {
    use super::canonical;
    use iced_x86::{Instruction, Register};

    fn decode(bytes: &[u8]) -> Vec<Instruction> {
        crate::scan::decoder(bytes, 0x1000).into_iter().collect()
    }

    #[test]
    fn a_copy_of_the_stack_pointer_reads_as_it() {
        // mov rax, rsp; mov [rax+8], rcx; ret
        let mut insns = decode(&[0x48, 0x89, 0xe0, 0x48, 0x89, 0x48, 0x08, 0xc3]);
        canonical(&mut insns);
        assert_eq!(insns[1].memory_base(), Register::RSP);
        // je +3 leads behind the copy, and `pop [rax]` counts from the pointer before it moves.
        let mut around = decode(&[0x74, 0x03, 0x48, 0x89, 0xe0, 0x48, 0x89, 0x48, 0x08, 0xc3]);
        canonical(&mut around);
        assert_eq!(around[2].memory_base(), Register::RAX);
        let mut pops = decode(&[0x48, 0x89, 0xe0, 0x8f, 0x00, 0xc3]);
        canonical(&mut pops);
        assert_eq!(pops[1].memory_base(), Register::RAX);
    }

    #[test]
    fn locals_through_an_rbp_set_after_the_allocation_read_through_rsp() {
        // push rbp; push rdi; sub rsp, 0x40; mov rbp, rsp; mov rax, [rbp+0x10]; lea rsp, [rbp+0x40];
        // pop rdi; pop rbp; ret
        let bytes = [
            0x55, 0x57, 0x48, 0x83, 0xec, 0x40, 0x48, 0x89, 0xe5, 0x48, 0x8b, 0x45, 0x10, 0x48, 0x8d, 0x65, 0x40, 0x5f,
            0x5d, 0xc3,
        ];
        let mut insns = decode(&bytes);
        canonical(&mut insns);
        assert_eq!(insns[4].memory_base(), Register::RSP, "the local read");
        assert_eq!(insns[5].memory_base(), Register::RBP, "the epilogue keeps its frame pointer");
        // A frame pointer set before the allocation (System V) is left alone.
        let mut sysv = decode(&[0x55, 0x48, 0x89, 0xe5, 0x48, 0x83, 0xec, 0x40, 0x48, 0x8b, 0x45, 0xf8, 0xc9, 0xc3]);
        canonical(&mut sysv);
        assert_eq!(sysv[3].memory_base(), Register::RBP);
    }
}
