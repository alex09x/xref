/*
 * XRef — AArch64 pseudo-C: the instructions that save registers for the caller
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A function keeps `x19` to `x30` and `d8` to `d15` for its caller. The stores that save them and the loads
//! that bring them back say nothing about what it computes. They can stand on one way only, behind an early
//! return.

use std::collections::BTreeSet;
use std::ops::Range;

use yaxpeax_arm::armv8::a64::{Opcode, Operand, SizeCode};

use super::super::decode::Kind;
use super::access::{Regs, gpr, is_pair_load, is_store, operand_regs};
use super::insn::{frame_bookkeeping, memory_type, width};
use super::{Line, is_call};

/// The places of the frame that a load or store names, by their distance from the stack pointer at the entry,
/// with the register that goes there or comes from there.
fn slots(line: &Line, (sp, fp): (Option<i64>, Option<i64>)) -> Vec<(i64, Regs)> {
    let Some(instruction) = &line.instruction else { return Vec::new() };
    let of = |base: u16| match base {
        31 => sp,
        29 => fp,
        _ => None,
    };
    let at = instruction.operands.iter().find_map(|operand| match *operand {
        Operand::RegPreIndex(base, offset, _) => of(base).map(|frame| frame + i64::from(offset)),
        Operand::RegPostIndex(base, _) => of(base),
        _ => None,
    });
    let pair = matches!(instruction.opcode, Opcode::STP | Opcode::STNP) || is_pair_load(instruction.opcode);
    let size = width(memory_type(instruction.opcode, &instruction.operands[0]));
    let registers = instruction.operands[..if pair { 2 } else { 1 }].iter().map(operand_regs);
    at.map(|at| (0..).map(|k| at + k * size).zip(registers).collect()).unwrap_or_default()
}

/// The registers that some way to the start of each block has written.
fn written(lines: &[Line], blocks: &[Range<usize>], range: &Range<u64>) -> Vec<Regs> {
    let mut entry = vec![0; blocks.len()];
    let mut queue: Vec<usize> = (0..blocks.len()).rev().collect();
    while let Some(block) = queue.pop() {
        let end = lines[blocks[block].clone()].iter().fold(entry[block], |set, line| set | line.writes);
        for next in super::successors(lines, blocks, block, range) {
            if entry[next] | end != entry[next] {
                entry[next] |= end;
                queue.push(next);
            }
        }
    }
    entry
}

/// The lines that save registers while they still hold what the caller left, and those that bring them back.
pub fn bookkeeping(
    lines: &[Line],
    blocks: &[Range<usize>],
    range: &Range<u64>,
    frame: &[(Option<i64>, Option<i64>)],
) -> Vec<bool> {
    let mut marks = vec![false; lines.len()];
    let moves = |line: &Line| line.instruction.as_ref().is_some_and(frame_bookkeeping) && !is_call(line);
    let stores = |line: &Line| line.instruction.as_ref().is_some_and(|instruction| is_store(instruction.opcode));
    let loads = |line: &Line| {
        let load = |opcode| is_pair_load(opcode) || opcode == Opcode::LDR;
        line.instruction.as_ref().is_some_and(|instruction| load(instruction.opcode))
    };
    let (mut saved, mut other) = (BTreeSet::new(), BTreeSet::new());
    for (block, mut written) in blocks.iter().zip(written(lines, blocks, range)) {
        for index in block.clone() {
            let line = &lines[index];
            if stores(line) {
                marks[index] = moves(line) && line.reads & written & !gpr(29) == 0;
                let places = slots(line, frame[index]);
                if marks[index] {
                    saved.extend(places);
                } else {
                    other.extend(places.into_iter().map(|(at, _)| at));
                }
            }
            written |= line.writes;
        }
    }
    // Saving or restoring only the frame pointer and the link register is frame bookkeeping
    // wherever it is (a frame set up on one path only).
    let frame_pair = gpr(29) | gpr(30);
    for (index, line) in lines.iter().enumerate().filter(|(_, line)| moves(line)) {
        let touched = if stores(line) { line.reads } else { line.writes };
        let own = touched & !frame_pair & !gpr(31) == 0 && (stores(line) || loads(line));
        let places = slots(line, frame[index]);
        let brought = |place: &(i64, Regs)| saved.contains(place) && !other.contains(&place.0);
        let back = loads(line) && !places.is_empty() && places.iter().all(brought);
        marks[index] |= own || back;
    }
    // Those right before a return, whatever else the frame holds.
    for index in (0..lines.len()).filter(|&index| lines[index].kind == Kind::Return) {
        for back in (0..index).rev() {
            let Some(instruction) = &lines[back].instruction else { break };
            let restores = loads(&lines[back]) && moves(&lines[back]);
            let adjusts = matches!(instruction.opcode, Opcode::ADD | Opcode::HINT)
                && matches!(instruction.operands[0], Operand::RegisterOrSP(SizeCode::X, 31) | Operand::Nothing);
            if !(restores || adjusts) {
                break;
            }
            marks[back] = restores;
        }
    }
    marks
}
