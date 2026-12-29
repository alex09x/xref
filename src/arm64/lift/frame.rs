/*
 * XRef — where the stack and the frame pointer of AArch64 code stand
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! `add sp, sp, #0x70; ret` can stand in the middle of a function. The code behind it runs in the frame of the jumps
//! that lead there, so the offsets follow the control flow.

use std::ops::Range;

use yaxpeax_arm::armv8::a64::{Opcode, Operand};

use super::Line;
use crate::arm64::decode::Kind;

/// `sp` and `x29`, by their distance from `sp` at the entry.
pub type Offsets = (Option<i64>, Option<i64>);

fn behind(line: &Line, (mut sp, mut fp): Offsets) -> Offsets {
    let Some(instruction) = &line.instruction else { return (sp, fp) };
    let ops = &instruction.operands;
    for operand in ops {
        if let Operand::RegPreIndex(31, offset, true) | Operand::RegPostIndex(31, offset) = *operand {
            sp = sp.map(|sp| sp + i64::from(offset));
        }
    }
    let immediate = match ops[2] {
        Operand::Immediate(value) => Some(i64::from(value)),
        Operand::ImmShift(value, shift) => Some(i64::from(value) << shift),
        _ => None,
    };
    match (instruction.opcode, ops[0], ops[1], immediate) {
        (Opcode::SUB, Operand::RegisterOrSP(_, 31), Operand::RegisterOrSP(_, 31), Some(n)) => sp = sp.map(|sp| sp - n),
        (Opcode::ADD, Operand::RegisterOrSP(_, 31), Operand::RegisterOrSP(_, 31), Some(n)) => sp = sp.map(|sp| sp + n),
        (Opcode::ADD, Operand::RegisterOrSP(_, 29), Operand::RegisterOrSP(_, 31), Some(n)) => {
            fp = sp.map(|sp| sp + n);
        }
        _ => {}
    }
    (sp, fp)
}

/// The offsets before each line. `next` says which blocks run behind one. A block that nothing leads to is an arm of a
/// jump through a table, and has the offsets from there.
pub fn offsets(lines: &[Line], blocks: &[Range<usize>], next: &dyn Fn(usize) -> Vec<usize>) -> Vec<Offsets> {
    let mut before: Vec<Offsets> = vec![(None, None); lines.len()];
    let mut entry: Vec<Option<Offsets>> = vec![None; blocks.len()];
    let (mut from_table, mut last) = (None, (Some(0), None));
    for first in 0..blocks.len() {
        if entry[first].is_some() {
            continue;
        }
        entry[first] = Some(from_table.unwrap_or(last));
        let mut open = vec![first];
        while let Some(block) = open.pop() {
            let mut offsets = entry[block].unwrap_or_default();
            for at in blocks[block].clone() {
                before[at] = offsets;
                offsets = behind(&lines[at], offsets);
            }
            last = offsets;
            if lines
                .get(blocks[block].end.wrapping_sub(1))
                .is_some_and(|line| matches!(line.kind, Kind::IndirectJump(_)))
            {
                from_table = Some(offsets);
            }
            for next in next(block) {
                if entry[next].is_none() {
                    entry[next] = Some(offsets);
                    open.push(next);
                }
            }
        }
    }
    before
}

/// Whether the function takes the place of a returned object in `x8`. An undefined value of the source can also leave a
/// `mov x0, x8` with whatever the caller had there.
pub fn takes_result_place(lines: &[Line], blocks: &[Range<usize>], next: &dyn Fn(usize) -> Vec<usize>) -> bool {
    use yaxpeax_arm::armv8::a64::SizeCode;
    const X8: u64 = 1 << 8;
    let leftover = |line: &Line| {
        let Some(instruction) = &line.instruction else { return false };
        let copies = instruction.opcode == Opcode::ORR && matches!(instruction.operands[0], Operand::Register(_, 0));
        let whole = |operand: &Operand| {
            !matches!(operand, Operand::Register(SizeCode::W, _) | Operand::Nothing | Operand::Immediate(_))
        };
        copies || !instruction.operands.iter().any(whole)
    };
    let (mut open, mut seen) = (vec![0], vec![false; blocks.len()]);
    while let Some(block) = open.pop() {
        if std::mem::replace(&mut seen[block], true) {
            continue;
        }
        let mut kept = true;
        for line in &lines[blocks[block].clone()] {
            if line.reads & X8 != 0 && !leftover(line) {
                return true;
            }
            if line.writes & X8 != 0 {
                kept = false;
                break;
            }
        }
        if kept {
            open.extend(next(block));
        }
    }
    false
}
