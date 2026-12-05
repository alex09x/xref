/*
 * XRef — The xmm operands and moves of the `run` interpreter
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Access to xmm operands (a memory operand is read at the size the instruction gives it; a
//! 16-byte access of an aligned form at a misaligned address is a stop, as the processor faults),
//! the SSE moves, and the dispatch of the SSE set to its arithmetic, conversion and integer parts.

use iced_x86::{Instruction, Mnemonic, OpKind};

use super::alu::mask;
use super::cpu::Cpu;
use super::fp::{lane, with_lane};
use super::stop::Fault;
use super::{sse_convert, sse_float, sse_int};

pub fn is_xmm(ins: &Instruction, i: u32) -> bool {
    ins.op_kind(i) == OpKind::Register && ins.op_register(i).is_xmm()
}

/// The forms that accept a misaligned 16-byte memory operand.
const fn unaligned(mnemonic: Mnemonic) -> bool {
    matches!(mnemonic, Mnemonic::Movups | Mnemonic::Movupd | Mnemonic::Movdqu)
}

fn memory_bytes(ins: &Instruction) -> usize {
    ins.memory_size().size()
}

fn checked_address(cpu: &Cpu<'_, '_>, ins: &Instruction) -> Result<u64, Fault> {
    let addr = cpu.address(ins)?;
    if memory_bytes(ins) == 16 && !unaligned(ins.mnemonic()) && addr % 16 != 0 {
        return Err(Fault::unsupported("misaligned 16-byte access"));
    }
    Ok(addr)
}

/// Operand `i`: a whole xmm register, or the memory operand zero-extended.
pub fn src(cpu: &Cpu<'_, '_>, ins: &Instruction, i: u32) -> Result<u128, Fault> {
    match ins.op_kind(i) {
        OpKind::Memory => {
            let addr = checked_address(cpu, ins)?;
            match memory_bytes(ins) {
                16 => cpu.mem.read_u128(addr),
                bytes @ (1 | 2 | 4 | 8) => cpu.mem.read(addr, u32::try_from(bytes * 8).unwrap_or(0)).map(u128::from),
                bytes => Err(Fault::unsupported(format!("{bytes}-byte xmm memory operand"))),
            }
        }
        OpKind::Register => cpu.m.xmm(ins.op_register(i)),
        kind => Err(Fault::unsupported(format!("operand {kind:?}"))),
    }
}

/// Store `value` to operand `i`: a whole xmm register, or its low bytes to the memory operand.
pub fn store(cpu: &mut Cpu<'_, '_>, ins: &Instruction, i: u32, value: u128) -> Result<(), Fault> {
    match ins.op_kind(i) {
        OpKind::Memory => {
            let addr = checked_address(cpu, ins)?;
            let bytes = memory_bytes(ins);
            if !matches!(bytes, 4 | 8 | 16) {
                return Err(Fault::unsupported(format!("{bytes}-byte xmm memory operand")));
            }
            cpu.mem.write_bytes(addr, &value.to_le_bytes()[..bytes])
        }
        _ => cpu.m.set_xmm(ins.op_register(i), value),
    }
}

/// Whether the SSE part of the interpreter executes `mnemonic` (string `movsd`/`cmpsd` excluded
/// by the caller).
pub const fn handles(mnemonic: Mnemonic) -> bool {
    is_move(mnemonic) || sse_float::handles(mnemonic) || sse_convert::handles(mnemonic) || sse_int::handles(mnemonic)
}

const fn is_move(mnemonic: Mnemonic) -> bool {
    matches!(
        mnemonic,
        Mnemonic::Movaps
            | Mnemonic::Movapd
            | Mnemonic::Movups
            | Mnemonic::Movupd
            | Mnemonic::Movdqa
            | Mnemonic::Movdqu
            | Mnemonic::Movq
            | Mnemonic::Movd
            | Mnemonic::Movsd
            | Mnemonic::Movss
            | Mnemonic::Movlpd
            | Mnemonic::Movhpd
            | Mnemonic::Movlps
            | Mnemonic::Movhps
            | Mnemonic::Movlhps
            | Mnemonic::Movhlps
    )
}

pub fn exec(cpu: &mut Cpu<'_, '_>, ins: &Instruction) -> Result<(), Fault> {
    let mnemonic = ins.mnemonic();
    if !is_move(mnemonic) {
        if sse_float::handles(mnemonic) {
            return sse_float::exec(cpu, ins);
        }
        if sse_convert::handles(mnemonic) {
            return sse_convert::exec(cpu, ins);
        }
        return sse_int::exec(cpu, ins);
    }
    match mnemonic {
        Mnemonic::Movq | Mnemonic::Movd => {
            // The MMX forms have the same mnemonics; they stop before any memory is read.
            if !(is_xmm(ins, 0) || is_xmm(ins, 1)) {
                return Err(Fault::unsupported("mmx register"));
            }
            scalar_move(cpu, ins)
        }
        Mnemonic::Movsd | Mnemonic::Movss => {
            let width = if mnemonic == Mnemonic::Movsd { 64 } else { 32 };
            let value = src(cpu, ins, 1)?;
            if is_xmm(ins, 0) && is_xmm(ins, 1) {
                let merged = with_lane(cpu.m.xmm(ins.op_register(0))?, 0, width, lane(value, 0, width));
                return cpu.m.set_xmm(ins.op_register(0), merged);
            }
            // A load clears the rest of the register; a store writes the low lane.
            store(cpu, ins, 0, u128::from(lane(value, 0, width)))
        }
        Mnemonic::Movlpd | Mnemonic::Movlps | Mnemonic::Movhpd | Mnemonic::Movhps => {
            let high = matches!(mnemonic, Mnemonic::Movhpd | Mnemonic::Movhps);
            let index = u32::from(high);
            if is_xmm(ins, 0) {
                let loaded = lane(src(cpu, ins, 1)?, 0, 64);
                let merged = with_lane(cpu.m.xmm(ins.op_register(0))?, index, 64, loaded);
                return cpu.m.set_xmm(ins.op_register(0), merged);
            }
            let value = lane(cpu.m.xmm(ins.op_register(1))?, index, 64);
            store(cpu, ins, 0, u128::from(value))
        }
        Mnemonic::Movlhps | Mnemonic::Movhlps => {
            let (from, to) = if mnemonic == Mnemonic::Movlhps { (0, 1) } else { (1, 0) };
            let moved = lane(cpu.m.xmm(ins.op_register(1))?, from, 64);
            let merged = with_lane(cpu.m.xmm(ins.op_register(0))?, to, 64, moved);
            cpu.m.set_xmm(ins.op_register(0), merged)
        }
        _ => {
            let value = src(cpu, ins, 1)?;
            store(cpu, ins, 0, value)
        }
    }
}

/// `movq`/`movd`: the low 64 or 32 bits; an xmm destination has the rest cleared.
fn scalar_move(cpu: &mut Cpu<'_, '_>, ins: &Instruction) -> Result<(), Fault> {
    let bits = if ins.mnemonic() == Mnemonic::Movq { 64 } else { 32 };
    let value = if is_xmm(ins, 1) {
        lane(cpu.m.xmm(ins.op_register(1))?, 0, bits)
    } else {
        match ins.op_kind(1) {
            OpKind::Memory => cpu.mem.read(cpu.address(ins)?, bits)?,
            OpKind::Register => cpu.m.get(ins.op_register(1))? & mask(bits),
            kind => return Err(Fault::unsupported(format!("operand {kind:?}"))),
        }
    };
    if is_xmm(ins, 0) {
        return cpu.m.set_xmm(ins.op_register(0), u128::from(value));
    }
    match ins.op_kind(0) {
        OpKind::Memory => {
            let addr = cpu.address(ins)?;
            cpu.mem.write(addr, bits, value)
        }
        _ => cpu.m.set(ins.op_register(0), value),
    }
}
