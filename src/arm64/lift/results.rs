/*
 * XRef — AArch64 pseudo-C: the results of calls
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A call stays an expression where one instruction takes its result. A second reader needs a variable, and so
//! does an instruction whose text has an operand twice: the call would run again. How many bits of `x0` a
//! function sets says whether a reader of `w0` takes a part of the result.

use std::ops::Range;

use yaxpeax_arm::armv8::a64::{Instruction, Opcode, Operand, SizeCode};

use super::super::decode::Kind;
use super::access::{Regs, gpr, is_store, operand_regs};
use super::{Function, Line, Signature, compare, is_call};
use crate::c_types::Types;

/// Whether the value that line `at` leaves in `register` is read exactly once before the block ends or the
/// register changes, with no store or call in between, and is not handed on: it can then be the call itself in
/// the expression reading it.
pub fn used_once((lines, register): (&[Line], Regs), at: usize, end: usize, live_out: Regs) -> bool {
    let mut read = false;
    for line in &lines[at + 1..end] {
        let effect = is_call(line) || line.instruction.as_ref().is_some_and(|i| is_store(i.opcode));
        if line.reads & register != 0 {
            // Read by one source operand (the first operand is the destination).
            let by_one = line.instruction.as_ref().is_some_and(|i| {
                i.operands[1..].iter().filter(|operand| operand_regs(operand) & register != 0).count() <= 1
            });
            if read || effect || !by_one {
                return false;
            }
            read = true;
        } else if effect && !read {
            return false;
        }
        if line.writes & register != 0 {
            return read;
        }
    }
    read && live_out & register == 0
}

/// The registers that line `at` writes and that are read more than once, or not in one expression. What it has
/// made of a call is a statement in these.
pub fn read_again(lines: &[Line], at: usize, end: usize, live_out: Regs) -> Regs {
    if is_call(&lines[at]) {
        return 0;
    }
    let targets = (0..64).map(|register| 1 << register).filter(|target| lines[at].writes & target != 0);
    targets.filter(|&target| !used_once((lines, target), at, end, live_out)).fold(0, |set, target| set | target)
}

/// `types` with those of the results of the functions that `function` calls; `callee` names one and says what
/// it gives back.
pub fn typed(mut types: Types, function: &Function, callee: &dyn Fn(u64) -> (String, Option<Signature>)) -> Types {
    for line in &function.lines {
        if let Kind::Call(target) = line.kind
            && let (name, Some(known)) = callee(target)
        {
            types.returns(name, known.ty, known.bits);
        }
    }
    types
}

/// Whether the text of `instruction` has each operand once, wherever its value goes. `behind` are the lines
/// that follow it in its block.
pub fn has_operands_once(instruction: &Instruction, behind: &[Line]) -> bool {
    use Opcode as O;
    let written_back = |operand: &Operand| {
        matches!(operand, Operand::RegPreIndex(_, _, true) | Operand::RegPostIndex(..) | Operand::RegPostIndexReg(..))
    };
    match instruction.opcode {
        O::ADD
        | O::SUB
        | O::AND
        | O::ORR
        | O::EOR
        | O::BIC
        | O::ORN
        | O::EON
        | O::UBFM
        | O::SBFM
        | O::MADD
        | O::MSUB
        | O::SMADDL
        | O::UMADDL
        | O::SDIV
        | O::UDIV
        | O::LSLV
        | O::LSRV
        | O::ASRV
        | O::FMOV
        | O::FADD
        | O::FSUB
        | O::FMUL
        | O::FDIV
        | O::FNEG
        | O::FCVT
        | O::CLZ
        | O::RBIT
        | O::REV
        | O::REV16
        | O::SCVTF
        | O::UCVTF
        | O::FCVTZS
        | O::FCVTZU
        | O::RET
        | O::CBZ
        | O::CBNZ
        | O::TBZ
        | O::TBNZ => true,
        O::LDR | O::LDRB | O::LDRH | O::LDRSB | O::LDRSH | O::LDRSW => !instruction.operands.iter().any(written_back),
        // One branch or one `cset` takes the condition.
        O::SUBS | O::ADDS | O::ANDS | O::FCMP | O::FCMPE => {
            let sets = |line: &&Line| line.instruction.is_some_and(|next| compare::sets_flags(next.opcode));
            let reads = |line: &&Line| line.instruction.is_some_and(|next| compare::codes_read(&next) != 0);
            let until = behind.iter().position(|line| sets(&line)).map_or(behind.len(), |at| at + 1);
            let result = matches!(instruction.operands[0], Operand::Register(_, 31))
                || matches!(instruction.opcode, O::FCMP | O::FCMPE);
            let codes = behind[..until].iter().filter_map(|line| line.instruction.as_ref().map(compare::codes_read));
            // The carry of a sum has its first operand twice.
            let carry = instruction.opcode == O::ADDS && codes.fold(0, |set, codes| set | codes) & 0b11_0000_1100 != 0;
            result && !carry && behind[..until].iter().filter(reads).count() <= 1
        }
        _ => false,
    }
}

/// How many low bits of `x0` `instruction` sets.
fn set_by(instruction: &Instruction) -> u8 {
    use Opcode as O;
    let ops = &instruction.operands;
    let whole = match ops[0] {
        Operand::Register(SizeCode::W, _) | Operand::RegisterOrSP(SizeCode::W, _) => 32,
        _ => 64,
    };
    let length = |value: u64| u8::try_from(64 - value.leading_zeros()).unwrap_or(64);
    let zero = |operand: &Operand| matches!(operand, Operand::Register(_, 31));
    // `ldrb w1, [x0], #1` moves the address.
    if operand_regs(&ops[0]) & gpr(0) == 0 {
        return 64;
    }
    match (instruction.opcode, ops[1], ops[2], ops[3]) {
        (O::LDRB | O::LDURB | O::LDARB, ..) => 8,
        (O::LDRH | O::LDURH | O::LDARH, ..) => 16,
        (O::CSINC, a, b, _) if zero(&a) && zero(&b) => 1,
        (O::MOVZ, Operand::Imm16(value) | Operand::ImmShift(value, 0), ..) => length(u64::from(value)),
        (O::AND, _, Operand::Imm64(mask), _) => length(mask).min(whole),
        (O::AND, _, Operand::Immediate(mask), _) => length(u64::from(mask)).min(whole),
        (O::UBFM, _, Operand::Immediate(rotate), Operand::Immediate(top)) if top >= rotate => {
            u8::try_from(top - rotate + 1).unwrap_or(whole).min(whole)
        }
        _ => whole,
    }
}

/// How many low bits of `x0` can be set where a function returns.
pub fn bits(
    lines: &[Line],
    blocks: &[Range<usize>],
    range: &Range<u64>,
    callee: &dyn Fn(u64) -> Option<Signature>,
) -> u8 {
    let given = |target: u64| callee(target).map_or(64, |known| known.bits);
    let mut entry: Vec<Option<u8>> = vec![None; blocks.len()];
    let Some(first) = entry.first_mut() else { return 64 };
    // The first parameter.
    *first = Some(64);
    let (mut queue, mut result) = (vec![0], 0);
    while let Some(block) = queue.pop() {
        let mut held = entry[block].unwrap_or(64);
        for line in &lines[blocks[block].clone()] {
            held = match line.kind {
                Kind::Call(target) => given(target),
                Kind::IndirectCall(_) => 64,
                Kind::Return => {
                    result = result.max(held);
                    held
                }
                Kind::Jump(target) if !range.contains(&target) => {
                    result = result.max(given(target));
                    held
                }
                Kind::IndirectJump(_) => return 64,
                _ if line.writes & gpr(0) != 0 => line.instruction.as_ref().map_or(64, set_by),
                _ => held,
            };
        }
        for next in super::successors(lines, blocks, block, range) {
            if entry[next].is_none_or(|known| known < held) {
                entry[next] = Some(held);
                queue.push(next);
            }
        }
    }
    result
}
