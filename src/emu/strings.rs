/*
 * XRef — String moves and stores of the `run` interpreter
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! `movs`/`stos` with or without `rep`. Each element counts as one instruction against
//! `--max-steps`, so a count beyond the remaining budget is a `step_limit` stop; a set direction
//! flag and 32-bit addressing are stops.

use iced_x86::{Instruction, Mnemonic, OpKind, Register};

use super::alu::{DF, mask};
use super::cpu::Cpu;
use super::machine::{RAX, RCX, RDI, RSI};
use super::stop::{Fault, Reason};

/// Whether a `movsd` is the string move (not the SSE scalar move of the same name), with 64-bit
/// or 32-bit addressing; [`exec`] refuses the second.
pub fn is_string(ins: &Instruction) -> bool {
    matches!(ins.op_kind(0), OpKind::MemoryESRDI | OpKind::MemoryESEDI)
}

pub fn exec(cpu: &mut Cpu<'_, '_>, ins: &Instruction) -> Result<(), Fault> {
    let bits: u32 = match ins.mnemonic() {
        Mnemonic::Movsb | Mnemonic::Stosb => 8,
        Mnemonic::Movsw | Mnemonic::Stosw => 16,
        Mnemonic::Movsd | Mnemonic::Stosd => 32,
        _ => 64,
    };
    if ins.op_kind(0) != OpKind::MemoryESRDI {
        return Err(Fault::unsupported("32-bit string addressing"));
    }
    if cpu.m.flag(DF) {
        return Err(Fault::unsupported("string operation with the direction flag set"));
    }
    if ins.has_repne_prefix() {
        return Err(Fault::unsupported("repne string move"));
    }
    let moves = matches!(ins.mnemonic(), Mnemonic::Movsb | Mnemonic::Movsw | Mnemonic::Movsd | Mnemonic::Movsq);
    // The source of a move takes a segment override; the destination is always `es`.
    if moves && matches!(ins.segment_prefix(), Register::FS | Register::GS) {
        return Err(Fault::unsupported("fs/gs segment"));
    }
    let rep = ins.has_rep_prefix();
    let count = if rep { cpu.m.gpr[RCX] } else { 1 };
    // The instruction itself was counted; every further element is one more step, counted when
    // it is attempted.
    if count.saturating_sub(1) > cpu.max_steps.saturating_sub(cpu.steps) {
        return Err(Fault::with(Reason::StepLimit, format!("rep count {count}")));
    }
    let size = u64::from(bits / 8);
    for element in 0..count {
        if element > 0 {
            cpu.steps += 1;
        }
        let value = if moves { cpu.mem.read(cpu.m.gpr[RSI], bits)? } else { cpu.m.gpr[RAX] & mask(bits) };
        cpu.mem.write(cpu.m.gpr[RDI], bits, value)?;
        cpu.m.gpr[RDI] = cpu.m.gpr[RDI].wrapping_add(size);
        if moves {
            cpu.m.gpr[RSI] = cpu.m.gpr[RSI].wrapping_add(size);
        }
        if rep {
            cpu.m.gpr[RCX] -= 1;
        }
    }
    Ok(())
}
