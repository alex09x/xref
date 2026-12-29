/*
 * XRef — which of several overlapping numbers on the stack a load reads
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! GCC's 32-bit code stores a `long double` at `[esp]` for one call and a `double` at `[esp+8]` later. A push of
//! `[esp+8]` reads a part of the one that was stored last, on every way to it.

use std::collections::{BTreeMap, HashMap};
use std::ops::Range;

use iced_x86::OpAccess::{CondRead, NoMemAccess, Read};
use iced_x86::{Instruction, InstructionInfoFactory, Mnemonic, OpKind};

use super::bytes;
use crate::fpu::lift::memory_type;
use crate::stack_frame::StackFrame;

/// The number that each place of 4 bytes belongs to, by where it starts.
type Owners = BTreeMap<i64, i64>;

/// The number that `ins` stores on the stack: where it starts and its size.
fn stored(ins: &Instruction, at: i64) -> Option<(i64, i64)> {
    let stores = matches!(ins.mnemonic(), Mnemonic::Fst | Mnemonic::Fstp | Mnemonic::Movsd);
    let ty = memory_type(ins.memory_size()).filter(|ty| crate::stack_args::places(ty) > 1)?;
    (stores && ins.op0_kind() == OpKind::Memory).then(|| (at, bytes(ty)))
}

fn step(factory: &mut InstructionInfoFactory, owners: &mut Owners, ins: &Instruction, at: i64) {
    let mut used = factory.info(ins).used_memory().iter().filter(|memory| memory.base() == ins.memory_base());
    // The operand of a push is read, and what it writes stands below.
    if ins.mnemonic() == Mnemonic::Push || !used.any(|memory| !matches!(memory.access(), Read | CondRead | NoMemAccess))
    {
        return;
    }
    let size = i64::try_from(ins.memory_size().size()).unwrap_or(0).max(1);
    owners.retain(|&place, _| place + 4 <= at || place >= at + size);
    if let Some((start, size)) = stored(ins, at) {
        owners.extend((start..start + size).step_by(4).map(|place| (place, start)));
    }
}

/// Where the number starts that a load of 4 bytes reads a part of, by the address of the load, in places where numbers
/// overlap. `blocks` are the blocks of `insns`, and `succs` those behind each one.
pub fn owners(
    insns: &[Instruction],
    (blocks, succs): (&[Range<usize>], &[Vec<usize>]),
    stack: &StackFrame,
) -> HashMap<u64, i64> {
    let mut found = HashMap::new();
    if crate::abi::ptr() != 4 || blocks.is_empty() {
        return found;
    }
    let place = |ins: &Instruction| stack.norm_by_ip.get(&ins.ip()).copied();
    let mut numbers: Vec<(i64, i64)> = insns.iter().filter_map(|ins| stored(ins, place(ins)?)).collect();
    numbers.sort_unstable();
    numbers.dedup();
    if !numbers.windows(2).any(|pair| pair[0].0 < pair[1].0 && pair[1].0 < pair[0].0 + pair[0].1) {
        return found;
    }
    let mut factory = InstructionInfoFactory::new();
    let mut entered: Vec<Option<Owners>> = vec![None; blocks.len()];
    entered[0] = Some(Owners::new());
    let mut open = vec![0];
    while let Some(block) = open.pop() {
        let mut owners = entered[block].clone().unwrap_or_default();
        for ins in &insns[blocks[block].clone()] {
            if let Some(at) = place(ins) {
                step(&mut factory, &mut owners, ins, at);
            }
        }
        for &next in &succs[block] {
            let mut both = entered[next].clone().unwrap_or_else(|| owners.clone());
            both.retain(|at, start| owners.get(at) == Some(start));
            if entered[next].as_ref() != Some(&both) {
                entered[next] = Some(both);
                open.push(next);
            }
        }
    }
    for (block, owners) in blocks.iter().zip(entered) {
        let Some(mut owners) = owners else { continue };
        for ins in &insns[block.clone()] {
            let Some(at) = place(ins) else { continue };
            let loads = ins.mnemonic() == Mnemonic::Push || ins.op0_kind() == OpKind::Register;
            let around = numbers.iter().filter(|(start, size)| *start <= at && at < start + size);
            if let Some(&start) = owners.get(&at)
                && loads
                && ins.memory_size().size() == 4
                && ins.mnemonic() != Mnemonic::Lea
                && around.count() > 1
            {
                found.insert(ins.ip(), start);
            }
            step(&mut factory, &mut owners, ins, at);
        }
    }
    found
}
