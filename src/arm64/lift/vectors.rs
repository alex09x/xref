/*
 * XRef — vectors and numbers that share a SIMD register
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! `v0` copies 16 bytes of a structure and has a double a few lines on: two variables, as no type of C is for
//! both (#568). Vectors also take the sign of a number: `mvni v2.4s, #0x80, lsl #24` and a `bsl` are
//! `copysignf` (#567).

use std::ops::Range;

use yaxpeax_arm::armv8::a64::{Instruction, Opcode, Operand, SIMDSizeCode};

use super::access::{Regs, is_pair_load, is_store, operand_regs};
use super::insn::value;
use super::state::{State, Value, trim};
use super::{Line, is_call};

/// Whether a register operand has a vector or 16 bytes.
const fn is_vector(operand: &Operand) -> bool {
    match operand {
        Operand::SIMDRegister(size, _) => !matches!(size, SIMDSizeCode::S | SIMDSizeCode::D),
        Operand::SIMDRegisterElements(..) => true,
        _ => false,
    }
}

/// Whether `instruction` works on the bits of a number in a vector register: the lifter knows what it does.
pub const fn is_scalar(opcode: Opcode) -> bool {
    matches!(
        opcode,
        Opcode::MOVI | Opcode::MVNI | Opcode::BSL | Opcode::BIT | Opcode::BIF | Opcode::FNEG | Opcode::FMOV
    )
}

/// The type of the numbers that a `bsl` and the like at `at` joins: the mask in front of it is for a `float` when
/// it is made of 4 bytes.
pub fn joined(lines: &[Line], at: usize) -> Option<&'static str> {
    let opcode =
        |line: &Line| line.instruction.as_ref().map(|instruction| (instruction.opcode, instruction.operands[1]));
    let (joins, _) = opcode(lines.get(at)?)?;
    if !matches!(joins, Opcode::BSL | Opcode::BIT | Opcode::BIF) {
        return None;
    }
    lines[at.saturating_sub(24)..at].iter().rev().filter_map(opcode).find_map(|mask| match mask {
        (Opcode::MVNI | Opcode::MOVI, Operand::ImmShift(0x80, 24)) => Some("f32"),
        (Opcode::MOVI, Operand::Imm64(u64::MAX)) => Some("f64"),
        _ => None,
    })
}

/// Whether `instruction` leaves a vector in the register that it writes.
pub const fn leaves_vector(instruction: &Instruction) -> bool {
    is_vector(&instruction.operands[0]) && !is_scalar(instruction.opcode)
}

/// The registers that `line` leaves with a vector, and all that it writes.
fn written(line: &Line) -> (Regs, Regs) {
    let Some(instruction) = line.instruction.as_ref().filter(|_| !is_call(line)) else { return (0, line.writes) };
    if is_store(instruction.opcode) || !leaves_vector(instruction) {
        return (0, line.writes);
    }
    let targets = if is_pair_load(instruction.opcode) { 2 } else { 1 };
    let set = instruction.operands[..targets].iter().fold(0, |set, operand| set | operand_regs(operand));
    (set & line.writes, line.writes)
}

/// For each of `blocks`, the registers that have a vector at its start, whichever way leads there.
pub fn on_entry(lines: &[Line], blocks: &[Range<usize>], successors: &dyn Fn(usize) -> Vec<usize>) -> Vec<Regs> {
    super::upper::on_every_way(lines, blocks, successors, &written)
}

/// The bits of a mask that `text` is, and the type of the numbers that it is for.
fn mask(text: &str) -> Option<(u64, &'static str)> {
    ["f64", "f32"].into_iter().find_map(|ty| {
        let bits = trim(text).strip_prefix(&format!("{ty}_from_bits(0x"))?.strip_suffix(')')?;
        Some((u64::from_str_radix(bits, 16).ok()?, ty))
    })
}

/// What an instruction with a mask for the sign computes: the mask itself, or a number with the sign of another.
pub fn computed(state: &State, instruction: &Instruction) -> Option<Value> {
    const ALL: u64 = u64::MAX;
    let ops = &instruction.operands;
    let constant = |bits: u64, ty: &str| Some(Value::constant(format!("{ty}_from_bits({bits:#x})")));
    match (instruction.opcode, ops[1]) {
        (Opcode::MVNI, Operand::ImmShift(0x80, 24)) => return constant(0x7fff_ffff, "f32"),
        (Opcode::MOVI, Operand::ImmShift(0x80, 24)) => return constant(0x8000_0000, "f32"),
        (Opcode::MOVI, Operand::Imm64(ALL)) => return constant(ALL, "f64"),
        (Opcode::FNEG, Operand::SIMDRegisterElements(..)) => {
            let known = mask(&value(state, &ops[1]).text);
            return known.filter(|&known| known == (ALL, "f64")).and_then(|_| constant(ALL >> 1, "f64"));
        }
        (Opcode::BSL | Opcode::BIT | Opcode::BIF, _) => {}
        _ => return None,
    }
    let [old, a, b] = [0, 1, 2].map(|operand| value(state, &ops[operand]));
    // The operand that selects, the one taken where its bits are set, and the other one.
    let (select, set, clear) = match instruction.opcode {
        Opcode::BSL => (old, a, b),
        Opcode::BIT => (b, a, old),
        _ => (b, old, a),
    };
    let (bits, ty) = mask(&select.text)?;
    let sign = if ty == "f64" { 1 << 63 } else { 1 << 31 };
    let (size, signed) = if bits == sign {
        (clear, set)
    } else if bits == sign - 1 {
        (set, clear)
    } else {
        return None;
    };
    let name = if ty == "f64" { "copysign" } else { "copysignf" };
    Some(Value {
        text: format!("{name}({}, {})", trim(&size.text), trim(&signed.text)),
        reads: size.reads | signed.reads,
        memory: size.memory || signed.memory,
        once: size.once || signed.once,
    })
}
