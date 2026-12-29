/*
 * xref — Ultra blazing fast cross-references of an x86-64 ELF binary
 * Copyright (c) 2026 Alexander Panasenko
 *
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Short straight-line scans after a call site: does the caller read a result register?

use std::ops::Range;

use iced_x86::{FlowControl, Instruction, InstructionInfoFactory, Mnemonic, OpAccess, Register, UsedRegister};

use super::sets_anew;
use crate::image::Image;
use crate::scan::{branch_target, decode};

/// How code reads a register before it writes it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Read {
    No,
    Yes,
    /// The code pushes it, and `eax` behind it or not. GCC pushes any register to align the stack.
    Pushed(bool),
}

fn slice_reads_reg(bytes: &[u8], start_ip: u64, limit: usize, reg: Register) -> (Read, Option<u64>) {
    let mut factory = InstructionInfoFactory::new();
    let (mut count, mut stopped, mut found_read, mut first_cond) = (0usize, false, Read::No, None);
    let mut pushed = false;
    decode(bytes, start_ip, |ins| {
        if std::mem::take(&mut pushed) {
            let other = ins.op0_register().full_register() == Register::RAX;
            found_read = Read::Pushed(ins.mnemonic() == Mnemonic::Push && other);
        }
        if stopped || count >= limit {
            stopped = true;
            return;
        }
        count += 1;
        if sets_anew(ins) == Some(reg) {
            stopped = true;
            return;
        }
        for u in factory.info(ins).used_registers() {
            if u.register().full_register() == reg {
                let acc = u.access();
                let read =
                    matches!(acc, OpAccess::Read | OpAccess::CondRead | OpAccess::ReadWrite | OpAccess::ReadCondWrite);
                pushed = read && ins.mnemonic() == Mnemonic::Push && ins.op0_register().is_gpr();
                found_read = if read { Read::Yes } else { Read::No };
                stopped = true;
                return;
            }
        }
        match ins.flow_control() {
            FlowControl::ConditionalBranch if first_cond.is_none() => first_cond = branch_target(ins),
            FlowControl::Next | FlowControl::ConditionalBranch => {}
            _ => stopped = true,
        }
    });
    (found_read, first_cond)
}

/// How the code behind `after_ip` in `function` reads `reg`: on the way straight on, and behind the first branch.
fn reads_behind(image: &Image, function: &Range<u64>, after_ip: u64, reg: Register) -> [Read; 2] {
    let code = |at: u64| image.read(at, usize::try_from(function.end.checked_sub(at)?).ok()?);
    let Some(bytes) = Some(after_ip).filter(|&at| at < function.end).and_then(code) else { return [Read::No; 2] };
    let (straight, branch) = slice_reads_reg(bytes, after_ip, 12, reg);
    let branch = branch.filter(|to| function.contains(to)).and_then(|to| Some((to, code(to)?)));
    [straight, branch.map_or(Read::No, |(to, bytes)| slice_reads_reg(bytes, to, 8, reg).0)]
}

/// Whether code immediately following `after_ip` inside `function` reads `reg` before overwriting it.
#[cfg(test)]
pub fn call_reads_reg(image: &Image, function: &Range<u64>, after_ip: u64, reg: Register) -> bool {
    reads_behind(image, function, after_ip, reg).iter().any(|read| *read != Read::No)
}

/// Whether the code behind the call of `callee` that ends at `after_ip` takes a result from `rdx`.
pub fn call_reads_rdx(image: &Image, function: &Range<u64>, callee: Option<u64>, after_ip: u64) -> bool {
    // GCC reads what it has left in a register that a callee of the same file does not change.
    let rdx = crate::ssa_cfg::gpr_idx(Register::RDX).map_or(0, |bit| 1 << bit);
    let changes = || crate::ssa_cfg::call_changes(image, callee) & rdx != 0;
    let ways = reads_behind(image, function, after_ip, Register::RDX);
    if ways.contains(&Read::Yes) && callee.is_some() && !changes() {
        return false;
    }
    // The two halves of a number go on the stack one behind the other.
    ways.contains(&Read::Yes)
        || ways.contains(&Read::Pushed(true)) && callee.is_none_or(|callee| ends_with_new_edx(image, callee))
}

/// Whether a way through the function at `start` ends with a value in `edx` that nothing has read, as the upper half
/// of a result is. A function that is not known can.
fn ends_with_new_edx(image: &Image, start: u64) -> bool {
    let Some(function) = image.function_at(start).filter(|function| function.start == start) else { return true };
    let Some(code) = image.code(&function) else { return true };
    let tables = crate::tables::tables_with_exits(image, &function);
    let mut starts = crate::tables::arms_within(&tables, &function);
    starts.insert(start);
    let mut insns = Vec::new();
    decode(code, start, |ins| {
        starts.extend(crate::scan::target_within(ins, &function));
        if !matches!(ins.flow_control(), FlowControl::Next | FlowControl::Call | FlowControl::IndirectCall) {
            starts.insert(ins.next_ip());
        }
        insns.push(*ins);
    });
    starts.remove(&function.end);
    let starts: Vec<u64> = starts.into_iter().collect();
    let code = crate::stack_pointer::Code { insns: &insns, starts: &starts, tables: &tables };
    let mut factory = InstructionInfoFactory::new();
    // Whether `edx` can be new behind an instruction, from whether it can be in front of it.
    let mut behind = |ins: &Instruction, new: bool| {
        let calls = matches!(ins.flow_control(), FlowControl::Call | FlowControl::IndirectCall);
        let used = factory.info(ins).used_registers().iter();
        let accesses: Vec<OpAccess> =
            used.filter(|used| used.register().full_register() == Register::RDX).map(UsedRegister::access).collect();
        let reads = accesses.iter().any(|access| !matches!(access, OpAccess::Write | OpAccess::CondWrite));
        let writes = accesses.iter().any(|access| !matches!(access, OpAccess::Read | OpAccess::CondRead));
        // The remainder of a division is there whether the code wants it or not.
        let divides = matches!(ins.mnemonic(), Mnemonic::Div | Mnemonic::Idiv);
        calls || writes && !divides || new && !reads && !divides
    };
    let mut entered = vec![None; starts.len()];
    let mut work = vec![(0, false)];
    while let Some((block, new)) = work.pop() {
        if entered[block].is_some_and(|known| known || !new) {
            continue;
        }
        entered[block] = Some(new);
        let range = code.block(block);
        let new = insns[range].iter().fold(new, |new, ins| behind(ins, new));
        let successors = code.successors(block);
        if successors.is_empty() && new {
            return true;
        }
        work.extend(successors.into_iter().map(|next| (next, new)));
    }
    false
}
