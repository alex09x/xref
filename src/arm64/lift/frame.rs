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

use yaxpeax_arm::armv8::a64::{Opcode, Operand, SizeCode};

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
                // Two ways with different offsets leave none.
                let same = |one: Option<i64>, two: Option<i64>| one.filter(|_| one == two);
                let met = entry[next].map_or(offsets, |(sp, fp)| (same(sp, offsets.0), same(fp, offsets.1)));
                if entry[next] != Some(met) {
                    entry[next] = Some(met);
                    open.push(next);
                }
            }
        }
    }
    before
}

/// Whether the function takes the place of a returned object in `x8`. An undefined value of the source can also leave a
/// `mov x0, x8; ret` or `csel x0, x8, x9, ne; ret` with whatever the caller had there.
pub fn takes_result_place(lines: &[Line], blocks: &[Range<usize>], next: &dyn Fn(usize) -> Vec<usize>) -> bool {
    let code = Code { lines, blocks, next };
    code.reads((0, blocks.first().map_or(0, |block| block.start)), 8, &|at, line| {
        let Some(instruction) = &line.instruction else { return true };
        let ops = &instruction.operands;
        let plain = |operand: &Operand| {
            use Operand::{ConditionCode, Nothing, RegShift, Register};
            matches!(operand, Register(..) | RegShift(..) | ConditionCode(_) | Nothing)
        };
        // `mov x0, x8` is `orr x0, xzr, x8`. A sum has more than the register had.
        let copies = matches!(ops[1], Operand::Register(_, 31)) && instruction.opcode == Opcode::ORR
            || instruction.opcode == Opcode::CSEL;
        if copies && matches!(ops[0], Operand::Register(_, 0)) && ops.iter().all(plain) {
            return code.reads(at, 0, &|_, line| line.kind != Kind::Return);
        }
        let whole = |operand: &Operand| {
            !matches!(operand, Operand::Register(SizeCode::W, _) | Operand::Nothing | Operand::Immediate(_))
        };
        ops.iter().any(whole)
    })
}

struct Code<'a> {
    lines: &'a [Line],
    blocks: &'a [Range<usize>],
    next: &'a dyn Fn(usize) -> Vec<usize>,
}

impl Code<'_> {
    /// Whether a line that `counts` reads what `x{register}` has in front of the line `from` of a block. `counts` also
    /// gets the place behind the line. A jump through a table can lead to such a line.
    fn reads(&self, from: (usize, usize), register: u16, counts: &dyn Fn((usize, usize), &Line) -> bool) -> bool {
        let mask = super::access::gpr(register);
        let (mut open, mut seen) = (vec![from], vec![false; self.blocks.len()]);
        while let Some((block, from)) = open.pop() {
            let mut kept = true;
            for (at, line) in self.lines.iter().enumerate().take(self.blocks[block].end).skip(from) {
                if line.reads & mask != 0 && counts((block, at + 1), line) || matches!(line.kind, Kind::IndirectJump(_))
                {
                    return true;
                }
                if line.writes & mask != 0 {
                    kept = false;
                    break;
                }
            }
            if kept {
                let next = (self.next)(block).into_iter().filter(|&next| !std::mem::replace(&mut seen[next], true));
                open.extend(next.map(|next| (next, self.blocks[next].start)));
            }
        }
        false
    }
}
