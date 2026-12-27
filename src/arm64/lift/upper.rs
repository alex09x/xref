/*
 * XRef — AArch64 pseudo-C: registers whose upper half is 0
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A variable of the listing stands for a register in the whole function, so it is as long as the longest
//! value there. Where every way has left 32 bits in it, a read of `w8` is the variable without a cast.

use std::ops::Range;

use yaxpeax_arm::armv8::a64::{Opcode, Operand, SizeCode};

use super::access::{Regs, gpr, is_pair_load, is_store};
use super::{Line, is_call};

/// The registers that `line` leaves with 32 bits, and all that it writes.
fn written(line: &Line) -> (Regs, Regs) {
    let Some(instruction) = line.instruction.as_ref().filter(|_| !is_call(line)) else { return (0, line.writes) };
    let opcode = instruction.opcode;
    if is_store(opcode) {
        return (0, line.writes);
    }
    let targets = if is_pair_load(opcode) { 2 } else { 1 };
    let short = |operand: &Operand| match (*operand, instruction.operands[1]) {
        (Operand::Register(SizeCode::W, n) | Operand::RegisterOrSP(SizeCode::W, n), _) => gpr(n),
        (Operand::Register(_, n), Operand::ImmShift(_, shift)) if opcode == Opcode::MOVZ && shift < 32 => gpr(n),
        _ => 0,
    };
    let short = instruction.operands[..targets].iter().fold(0, |set, operand| set | short(operand));
    (short & line.writes, line.writes)
}

/// For each of `blocks`, the registers whose upper half is 0 at its start, whichever way leads there.
pub fn clear(lines: &[Line], blocks: &[Range<usize>], successors: &dyn Fn(usize) -> Vec<usize>) -> Vec<Regs> {
    on_every_way(lines, blocks, successors, &written)
}

/// For each of `blocks`, the registers that every way to its start leaves with a property. `written` gives the
/// registers that a line writes with it, and all that it writes.
pub fn on_every_way(
    lines: &[Line],
    blocks: &[Range<usize>],
    successors: &dyn Fn(usize) -> Vec<usize>,
    written: &dyn Fn(&Line) -> (Regs, Regs),
) -> Vec<Regs> {
    let mut entry: Vec<Option<Regs>> = vec![None; blocks.len()];
    let mut queue = Vec::new();
    if let Some(first) = entry.first_mut() {
        *first = Some(0);
        queue.push(0);
    }
    while let Some(block) = queue.pop() {
        let start = entry[block].unwrap_or(0);
        let end = lines[blocks[block].clone()].iter().fold(start, |set, line| {
            let (with, all) = written(line);
            (set & !all) | with
        });
        for next in successors(block) {
            let both = entry[next].map_or(end, |known| known & end);
            if entry[next] != Some(both) {
                entry[next] = Some(both);
                queue.push(next);
            }
        }
    }
    entry.into_iter().map(Option::unwrap_or_default).collect()
}
