/*
 * XRef — AArch64 pseudo-C: the registers each instruction reads and writes (#347)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Liveness needs what an instruction reads and writes. Registers are numbered 0 to 30 for the
//! general-purpose ones and 32 to 63 for the SIMD and floating-point ones; the stack pointer and
//! the zero register (31) are never variables. Most instructions write their first operand and
//! read the rest; stores read every register, loads write their first one or two, a pre- or
//! post-indexed address writes its base back, and a call reads the argument registers and
//! writes every register the AAPCS64 convention lets a callee change.

use yaxpeax_arm::armv8::a64::{Instruction, Opcode, Operand};

/// A set of registers, one bit each.
pub type Regs = u64;

/// The general-purpose register `n` (31, the stack pointer or zero register, is none).
pub const fn gpr(n: u16) -> Regs {
    if n < 31 { 1 << n } else { 0 }
}

/// The SIMD and floating-point register `n`.
pub const fn simd(n: u16) -> Regs {
    if n < 32 { 1 << (32 + n) } else { 0 }
}

/// `x0` to `x7` and `v0` to `v7`: the argument registers.
pub const ARGUMENTS: Regs = 0xff | (0xff << 32);
/// What a call may change: `x0` to `x18`, `x30`, `v0` to `v7` and `v16` to `v31`.
pub const CLOBBERED: Regs = 0x7_ffff | (1 << 30) | (0xff << 32) | (0xffff_u64 << 48);

/// The register an operand names, as a set.
pub const fn operand_regs(operand: &Operand) -> Regs {
    match *operand {
        Operand::Register(_, n) | Operand::RegisterOrSP(_, n) | Operand::RegShift(_, _, _, n) => gpr(n),
        Operand::RegisterPair(_, n) => gpr(n) | gpr(n + 1),
        Operand::SIMDRegister(_, n)
        | Operand::SIMDRegisterElements(_, n, _)
        | Operand::SIMDRegisterElementsLane(_, n, _, _)
        | Operand::SIMDRegisterElementsMultipleLane(_, n, _, _, _) => simd(n),
        Operand::RegPreIndex(base, _, _) | Operand::RegPostIndex(base, _) => gpr(base),
        Operand::RegRegOffset(base, index, _, _, _) | Operand::RegPostIndexReg(base, index) => gpr(base) | gpr(index),
        _ => 0,
    }
}

/// Whether an opcode stores its register operands rather than writing the first.
pub const fn is_store(opcode: Opcode) -> bool {
    matches!(
        opcode,
        Opcode::STR
            | Opcode::STRB
            | Opcode::STRH
            | Opcode::STUR
            | Opcode::STURB
            | Opcode::STURH
            | Opcode::STP
            | Opcode::STNP
            | Opcode::STLR
            | Opcode::STLRB
            | Opcode::STLRH
            | Opcode::STTR
            | Opcode::STTRB
            | Opcode::STTRH
    )
}

/// Whether an opcode loads two registers.
pub const fn is_pair_load(opcode: Opcode) -> bool {
    matches!(opcode, Opcode::LDP | Opcode::LDPSW | Opcode::LDNP | Opcode::LDXP | Opcode::LDAXP)
}

/// Whether an opcode only reads its operands (a compare, a test, a branch on a register).
const fn reads_only(opcode: Opcode) -> bool {
    matches!(
        opcode,
        Opcode::CBZ
            | Opcode::CBNZ
            | Opcode::TBZ
            | Opcode::TBNZ
            | Opcode::BR
            | Opcode::BLR
            | Opcode::RET
            | Opcode::FCMP
            | Opcode::FCMPE
            | Opcode::FCCMP
            | Opcode::FCCMPE
            | Opcode::CCMP
            | Opcode::CCMN
    )
}

/// Whether an opcode signs a pointer in place, checks one or takes its signature away.
const fn signs(opcode: Opcode) -> bool {
    use Opcode as O;
    matches!(
        opcode,
        O::PACIA
            | O::PACIB
            | O::PACDA
            | O::PACDB
            | O::PACIZA
            | O::PACIZB
            | O::PACDZA
            | O::PACDZB
            | O::AUTIA
            | O::AUTIB
            | O::AUTDA
            | O::AUTDB
            | O::AUTIZA
            | O::AUTIZB
            | O::AUTDZA
            | O::AUTDZB
            | O::XPACI
            | O::XPACD
    )
}

/// What an instruction reads and writes.
pub fn access(instruction: &Instruction) -> (Regs, Regs) {
    let operands = &instruction.operands;
    let opcode = instruction.opcode;
    let all = operands.iter().fold(0, |set, operand| set | operand_regs(operand));
    // An address written back changes its base.
    let written_back = operands.iter().fold(0, |set, operand| match *operand {
        Operand::RegPreIndex(base, _, true) | Operand::RegPostIndex(base, _) | Operand::RegPostIndexReg(base, _) => {
            set | gpr(base)
        }
        _ => set,
    });
    match opcode {
        Opcode::BL => (ARGUMENTS, CLOBBERED),
        Opcode::BLR => (ARGUMENTS | all, CLOBBERED),
        _ if is_store(opcode) || reads_only(opcode) => (all, written_back),
        _ if is_pair_load(opcode) => {
            let targets = operand_regs(&operands[0]) | operand_regs(&operands[1]);
            // `ldp x0, x1, [x0]` reads the address first.
            (operands[2..].iter().fold(0, |set, operand| set | operand_regs(operand)), targets | written_back)
        }
        // `movk` and `bfi` keep the bits they do not set.
        Opcode::MOVK | Opcode::BFM | Opcode::BSL | Opcode::BIT | Opcode::BIF => (all, operand_regs(&operands[0])),
        // A signature goes into the pointer that the register has.
        _ if signs(opcode) => (all, operand_regs(&operands[0])),
        _ => {
            let target = operand_regs(&operands[0]);
            let rest = operands[1..].iter().fold(0, |set, operand| set | operand_regs(operand));
            (rest, target | written_back)
        }
    }
}
