/*
 * XRef — String moves and stores of the `run` interpreter
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! `movs`, `stos`, `lods`, `scas` and `cmps` with or without `rep`. Each element counts as one instruction against
//! `--max-steps`, so a count beyond the remaining budget is a `step_limit` stop; a set direction
//! flag and 32-bit addressing are stops.

use iced_x86::{Instruction, Mnemonic, OpKind, Register};

use super::alu::{DF, STATUS, ZF, mask, sub};
use super::cpu::Cpu;
use super::machine::{RAX, RCX, RDI, RSI};
use super::stop::{Fault, Reason};

/// Whether an instruction is a string one: `movsd` and `cmpsd` are SSE instructions too. With 64-bit or
/// 32-bit addressing; [`exec`] refuses the second.
pub fn is_string(ins: &Instruction) -> bool {
    ins.is_string_instruction()
        && !matches!(ins.mnemonic(), Mnemonic::Insb | Mnemonic::Insw | Mnemonic::Insd)
        && !matches!(ins.mnemonic(), Mnemonic::Outsb | Mnemonic::Outsw | Mnemonic::Outsd)
}

/// What an instruction does with one element.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Does {
    Move,
    Store,
    Load,
    /// Compare `rax` or the element at `rsi` with the one at `rdi`.
    Scan,
    Compare,
}

const fn form(mnemonic: Mnemonic) -> (Does, u32) {
    use Mnemonic as M;
    let bits = match mnemonic {
        M::Movsb | M::Stosb | M::Lodsb | M::Scasb | M::Cmpsb => 8,
        M::Movsw | M::Stosw | M::Lodsw | M::Scasw | M::Cmpsw => 16,
        M::Movsd | M::Stosd | M::Lodsd | M::Scasd | M::Cmpsd => 32,
        _ => 64,
    };
    let does = match mnemonic {
        M::Movsb | M::Movsw | M::Movsd | M::Movsq => Does::Move,
        M::Stosb | M::Stosw | M::Stosd | M::Stosq => Does::Store,
        M::Lodsb | M::Lodsw | M::Lodsd | M::Lodsq => Does::Load,
        M::Scasb | M::Scasw | M::Scasd | M::Scasq => Does::Scan,
        _ => Does::Compare,
    };
    (does, bits)
}

pub fn exec(cpu: &mut Cpu<'_, '_>, ins: &Instruction) -> Result<(), Fault> {
    let (does, bits) = form(ins.mnemonic());
    if (0..ins.op_count()).any(|operand| {
        matches!(
            ins.op_kind(operand),
            OpKind::MemoryESEDI | OpKind::MemorySegESI | OpKind::MemoryESDI | OpKind::MemorySegSI
        )
    }) {
        return Err(Fault::unsupported("32-bit string addressing"));
    }
    if cpu.m.flag(DF) {
        return Err(Fault::unsupported("string operation with the direction flag set"));
    }
    let compares = matches!(does, Does::Scan | Does::Compare);
    if ins.has_repne_prefix() && !compares {
        return Err(Fault::unsupported("repne string move"));
    }
    let moves = matches!(does, Does::Move | Does::Load | Does::Compare);
    // The source of a move takes a segment override; the destination is always `es`.
    if moves && matches!(ins.segment_prefix(), Register::FS | Register::GS) {
        return Err(Fault::unsupported("fs/gs segment"));
    }
    let rep = ins.has_rep_prefix() || ins.has_repne_prefix();
    let count = if rep { cpu.m.gpr[RCX] } else { 1 };
    // The instruction itself was counted; every further element is one more step, counted when
    // it is attempted.
    // A comparison can end long before the count does.
    let left = cpu.max_steps.saturating_sub(cpu.steps);
    if !compares && count.saturating_sub(1) > left {
        return Err(Fault::with(Reason::StepLimit, format!("rep count {count}")));
    }
    let size = u64::from(bits / 8);
    for element in 0..count {
        if element > 0 {
            if element > left {
                return Err(Fault::with(Reason::StepLimit, format!("rep count {count}")));
            }
            cpu.steps += 1;
        }
        let value = if moves { cpu.mem.read(cpu.m.gpr[RSI], bits)? } else { cpu.m.gpr[RAX] & mask(bits) };
        match does {
            Does::Move | Does::Store => cpu.mem.write(cpu.m.gpr[RDI], bits, value)?,
            Does::Load => {
                let kept = if bits >= 32 { 0 } else { cpu.m.gpr[RAX] & !mask(bits) };
                cpu.m.gpr[RAX] = kept | value;
            }
            Does::Scan | Does::Compare => {
                let other = cpu.mem.read(cpu.m.gpr[RDI], bits)?;
                cpu.m.update_flags(STATUS, sub(value, other, false, bits).1);
            }
        }
        if does != Does::Load {
            cpu.m.gpr[RDI] = cpu.m.gpr[RDI].wrapping_add(size);
        }
        if moves {
            cpu.m.gpr[RSI] = cpu.m.gpr[RSI].wrapping_add(size);
        }
        if rep {
            cpu.m.gpr[RCX] -= 1;
        }
        // `repe` goes on while the elements are equal, `repne` until they are.
        if rep && compares && cpu.m.flag(ZF) == ins.has_repne_prefix() {
            break;
        }
    }
    Ok(())
}
