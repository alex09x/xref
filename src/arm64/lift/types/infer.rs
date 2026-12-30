/*
 * XRef — Infer AArch64 register and stack types across basic blocks
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

use std::collections::BTreeMap;

use yaxpeax_arm::armv8::a64::{Opcode, Operand, SizeCode};

use super::super::{Function, Returned, is_call, successors, vectors};
use super::{
    Facts, Regs, Slot, Use, compared, memory, note, note_numbers, note_slots, numbers, operand_register, split,
};
use crate::arm64::decode::Kind;

/// For each block, the registers that can still hold what the caller has put there.
fn passed_on(function: &Function) -> Vec<Regs> {
    let writes = |block: usize| function.lines[function.blocks[block].clone()].iter().fold(0, |set, l| set | l.writes);
    let mut held = vec![0; function.blocks.len()];
    let mut queue = Vec::new();
    if let Some(entry) = held.first_mut() {
        *entry = Regs::MAX;
        queue.push(0);
    }
    while let Some(block) = queue.pop() {
        let behind = held[block] & !writes(block);
        for next in successors(&function.lines, &function.blocks, block, &function.range) {
            if behind & !held[next] != 0 {
                held[next] |= behind;
                queue.push(next);
            }
        }
    }
    held
}

impl Facts {
    #[allow(clippy::too_many_lines)] // One pass over the lines.
    pub fn of(function: &Function) -> Self {
        let mut regs = [Use::default(); 64];
        let mut params = [Use::default(); 64];
        let mut written: u64 = 0;
        let passed = passed_on(function);
        let mut starts = function.blocks.iter().zip(&passed).peekable();
        let mut whole = function.live_in.first().copied().unwrap_or(0);
        let mut returned = Use::default();
        let mut slots: BTreeMap<i64, Slot> = BTreeMap::new();
        let mut last_compare: Vec<usize> = Vec::new();
        // Does any return path leave the first argument in x0?
        let mut gives_back = false;
        let live = whole;
        let integer = function.returned == Returned::Integer;
        for (index, line) in function.lines.iter().enumerate() {
            if let Some((_, &held)) = starts.next_if(|(block, _)| block.start == index) {
                written = !held;
            }
            gives_back |= integer && line.kind == Kind::Return && live & !written & 1 != 0;
            let Some(instruction) = &line.instruction else { continue };
            let ops = &instruction.operands;
            let opcode = instruction.opcode;
            // A parameter that goes on to a callee as it is.
            for register in (0..8).filter(|n| line.whole & !written & (1 << n) != 0) {
                params[register].wide = true;
            }
            let mut here = [Use::default(); 64];
            // `movi v0.2d, #0` clears a register for any type.
            for operand in ops.iter().filter(|_| !vectors::is_scalar(opcode) || opcode == Opcode::FMOV) {
                note(&mut here, operand);
            }
            let joined = vectors::joined(&function.lines, index);
            if let Some(ty) = joined {
                note_numbers(&mut here, instruction, ty);
            }
            for n in numbers(instruction) {
                here[n].number = true;
            }
            if let Some((base, offset)) = ops.iter().find_map(memory) {
                let (sp, fp) = function.frame[index];
                let frame = match base {
                    31 => sp,
                    29 => fp,
                    _ => None,
                };
                if let Some(frame) = frame {
                    if !function.bookkeeping[index] {
                        note_slots(&mut slots, instruction, frame + offset);
                    }
                } else if base < 31 && base != 29 {
                    here[usize::from(base)].pointer = true;
                }
            }
            match opcode {
                Opcode::SUBS | Opcode::ADDS => last_compare = ops[1..3].iter().filter_map(compared).collect(),
                Opcode::CCMP | Opcode::CCMN => last_compare = ops[0..2].iter().filter_map(compared).collect(),
                Opcode::Bcc(code) if (10..=13).contains(&code) => {
                    for &n in &last_compare {
                        here[n].signed = true;
                    }
                }
                Opcode::CSEL | Opcode::CSINC | Opcode::CSINV | Opcode::CSNEG => {
                    if let Operand::ConditionCode(code) = ops[3]
                        && (10..=13).contains(&code)
                    {
                        for &n in &last_compare {
                            here[n].signed = true;
                        }
                    }
                }
                Opcode::SDIV | Opcode::ASRV => {
                    for n in ops[..3].iter().filter_map(compared) {
                        here[n].signed = true;
                    }
                }
                Opcode::LDRSB | Opcode::LDRSH | Opcode::LDRSW | Opcode::LDURSB | Opcode::LDURSH | Opcode::LDURSW => {
                    if let Some(n) = compared(&ops[0]) {
                        here[n].signed = true;
                    }
                }
                _ => {}
            }
            // A parameter's type comes from the reads that no write to the register stands in front of on
            // some way from the entry: other values in the register are other variables. The operands read
            // count, without a destination's width.
            let mut read = [Use::default(); 64];
            let mut destination = [Use::default(); 64];
            if let Some(ty) = joined {
                note_numbers(&mut read, instruction, ty);
            }
            for (position, operand) in ops.iter().enumerate().filter(|_| joined.is_none()) {
                let written_here = operand_register(operand).is_some_and(|n| line.writes & (1 << n) != 0);
                note(if position == 0 && written_here { &mut destination } else { &mut read }, operand);
            }
            if !is_call(line) {
                returned.merge(destination[0], line.writes & 1 != 0);
            }
            for (register, entry) in here.iter().enumerate() {
                regs[register].merge(*entry, true);
                if written & (1 << register) == 0 {
                    read[register].pointer |= entry.pointer;
                    read[register].signed |= entry.signed;
                    read[register].number |= entry.number;
                    params[register].merge(read[register], line.reads & (1 << register) != 0);
                }
            }
            let narrow = !is_call(line)
                && ops.iter().all(|operand| !matches!(operand, Operand::Register(SizeCode::X, _)))
                && matches!(ops[0], Operand::Register(SizeCode::W, _) | Operand::RegisterOrSP(SizeCode::W, _));
            if !narrow {
                whole |= line.writes;
            }
            written |= line.writes;
        }
        // Reading w0 leaves the high half of x0 intact. Use the width across all return paths,
        // including those that return the argument unchanged or forward the result of a call.
        returned.wide |= function.result_bits > 32;
        params[0].wide |= gives_back;
        split(&mut slots);
        Self { regs, params, whole, returned, slots }
    }
}
