/*
 * XRef — Integer moves, arithmetic, logic and shifts of the `run` interpreter
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! `mov`/`movzx`/`movsx`/`movsxd`/`lea`/`xchg`/`bswap`, sign extensions of `rax`, flag
//! instructions, the two-operand ALU group, `inc`/`dec`/`neg`/`not`, shifts and rotates, and
//! `cmovcc`/`setcc`.

use iced_x86::{Instruction, Mnemonic, OpKind, Register};

use super::alu::{self, CF, DF, STATUS, Shift, mask, sext};
use super::cpu::{Cpu, width};
use super::machine::{RAX, RDX};
use super::stop::Fault;

pub fn data(cpu: &mut Cpu<'_, '_>, ins: &Instruction) -> Result<(), Fault> {
    let bits = width(ins, 0);
    match ins.mnemonic() {
        Mnemonic::Mov | Mnemonic::Movzx => {
            let value = cpu.read(ins, 1)?;
            cpu.write(ins, 0, value)
        }
        Mnemonic::Movsx | Mnemonic::Movsxd => {
            let value = sext(cpu.read(ins, 1)?, width(ins, 1));
            cpu.write(ins, 0, value & mask(bits))
        }
        Mnemonic::Lea => {
            if ins.op_kind(1) != OpKind::Memory {
                return Err(Fault::unsupported("lea without memory operand"));
            }
            // An EIP-relative operand goes the general way, which refuses 32-bit addressing.
            let addr =
                if ins.memory_base() == Register::RIP { ins.ip_rel_memory_address() } else { lea_address(cpu, ins)? };
            cpu.write(ins, 0, addr & mask(bits))
        }
        Mnemonic::Xchg => {
            let (a, b) = (cpu.read(ins, 0)?, cpu.read(ins, 1)?);
            cpu.write(ins, 0, b)?;
            cpu.write(ins, 1, a)
        }
        Mnemonic::Bswap => {
            let value = cpu.read(ins, 0)?;
            let swapped = match bits {
                64 => value.swap_bytes(),
                32 => u64::from(u32::try_from(value & mask(32)).unwrap_or(0).swap_bytes()),
                _ => return Err(Fault::unsupported("16-bit bswap")),
            };
            cpu.write(ins, 0, swapped)
        }
        Mnemonic::Cbw => set_low(cpu, Register::AX, sext(cpu.m.gpr[RAX], 8)),
        Mnemonic::Cwde => set_low(cpu, Register::EAX, sext(cpu.m.gpr[RAX], 16)),
        Mnemonic::Cdqe => {
            cpu.m.gpr[RAX] = sext(cpu.m.gpr[RAX], 32);
            Ok(())
        }
        Mnemonic::Cwd => set_low(cpu, Register::DX, sign_fill(cpu.m.gpr[RAX], 16)),
        Mnemonic::Cdq => set_low(cpu, Register::EDX, sign_fill(cpu.m.gpr[RAX], 32)),
        Mnemonic::Cqo => {
            cpu.m.gpr[RDX] = sign_fill(cpu.m.gpr[RAX], 64);
            Ok(())
        }
        Mnemonic::Clc => {
            cpu.m.update_flags(CF, 0);
            Ok(())
        }
        Mnemonic::Stc => {
            cpu.m.update_flags(CF, CF);
            Ok(())
        }
        Mnemonic::Cmc => {
            cpu.m.update_flags(CF, !cpu.m.flags);
            Ok(())
        }
        Mnemonic::Cld => {
            cpu.m.update_flags(DF, 0);
            Ok(())
        }
        _ => Ok(()),
    }
}

/// `lea` ignores segments: the plain base + index * scale + displacement.
fn lea_address(cpu: &Cpu<'_, '_>, ins: &Instruction) -> Result<u64, Fault> {
    let register = |register: Register| match register {
        Register::None => Ok(0),
        _ if register.size() == 8 => cpu.m.get(register),
        _ => Err(Fault::unsupported("32-bit addressing")),
    };
    if super::cpu::absolute_32(ins) {
        return Err(Fault::unsupported("32-bit addressing"));
    }
    let scaled = register(ins.memory_index())?.wrapping_mul(u64::from(ins.memory_index_scale()));
    Ok(register(ins.memory_base())?.wrapping_add(scaled).wrapping_add(ins.memory_displacement64()))
}

const fn sign_fill(value: u64, bits: u32) -> u64 {
    if alu::msb(value & mask(bits), bits) { u64::MAX } else { 0 }
}

fn set_low(cpu: &mut Cpu<'_, '_>, register: Register, value: u64) -> Result<(), Fault> {
    cpu.m.set(register, value)
}

pub fn arith(cpu: &mut Cpu<'_, '_>, ins: &Instruction) -> Result<(), Fault> {
    let bits = width(ins, 0);
    let a = cpu.read(ins, 0)?;
    let carry = cpu.m.flag(CF);
    let unary = |cpu: &mut Cpu<'_, '_>, (result, flags): (u64, u64), affected: u64| {
        cpu.m.update_flags(affected, flags);
        cpu.write(ins, 0, result)
    };
    match ins.mnemonic() {
        Mnemonic::Inc => return unary(cpu, alu::add(a, 1, false, bits), STATUS & !CF),
        Mnemonic::Dec => return unary(cpu, alu::sub(a, 1, false, bits), STATUS & !CF),
        Mnemonic::Neg => return unary(cpu, alu::sub(0, a, false, bits), STATUS),
        Mnemonic::Not => return cpu.write(ins, 0, !a & mask(bits)),
        Mnemonic::Xadd => {
            // The source takes the destination's old value and the destination the sum. A memory
            // destination is stored first, at the address its registers gave before the source
            // changed; with one register on both sides the sum is what stays.
            let (result, flags) = alu::add(a, cpu.read(ins, 1)?, false, bits);
            cpu.m.update_flags(STATUS, flags);
            if ins.op_kind(0) == OpKind::Memory {
                cpu.write(ins, 0, result)?;
                return cpu.write(ins, 1, a);
            }
            cpu.write(ins, 1, a)?;
            return cpu.write(ins, 0, result);
        }
        Mnemonic::Cmpxchg => return compare_exchange(cpu, ins, a, bits),
        _ => {}
    }
    let b = cpu.read(ins, 1)?;
    let (result, flags) = match ins.mnemonic() {
        Mnemonic::Add => alu::add(a, b, false, bits),
        Mnemonic::Adc => alu::add(a, b, carry, bits),
        Mnemonic::Sub | Mnemonic::Cmp => alu::sub(a, b, false, bits),
        Mnemonic::Sbb => alu::sub(a, b, carry, bits),
        Mnemonic::And | Mnemonic::Test => ((a & b) & mask(bits), alu::logic(a & b, bits)),
        Mnemonic::Or => ((a | b) & mask(bits), alu::logic(a | b, bits)),
        Mnemonic::Xor => ((a ^ b) & mask(bits), alu::logic(a ^ b, bits)),
        mnemonic => return Err(Fault::unsupported(format!("{mnemonic:?}"))),
    };
    cpu.m.update_flags(STATUS, flags);
    if matches!(ins.mnemonic(), Mnemonic::Cmp | Mnemonic::Test) { Ok(()) } else { cpu.write(ins, 0, result) }
}

/// `cmpxchg`: the accumulator is compared with the destination `a`. Equal stores the source in
/// the destination; otherwise the destination is written back unchanged (the processor writes it
/// either way) and loaded into the accumulator. One thread runs, so `lock` changes nothing.
fn compare_exchange(cpu: &mut Cpu<'_, '_>, ins: &Instruction, a: u64, bits: u32) -> Result<(), Fault> {
    let accumulator = match bits {
        8 => Register::AL,
        16 => Register::AX,
        32 => Register::EAX,
        _ => Register::RAX,
    };
    let (difference, flags) = alu::sub(cpu.m.gpr[RAX], a, false, bits);
    cpu.m.update_flags(STATUS, flags);
    if difference == 0 {
        let source = cpu.read(ins, 1)?;
        return cpu.write(ins, 0, source);
    }
    // On a miss the processor writes a memory destination back as it was (a read-only one
    // faults); a register destination is left alone, upper half included.
    if ins.op_kind(0) == OpKind::Memory {
        cpu.write(ins, 0, a)?;
    }
    cpu.m.set(accumulator, a & mask(bits))
}

pub fn shift(cpu: &mut Cpu<'_, '_>, ins: &Instruction) -> Result<(), Fault> {
    let bits = width(ins, 0);
    let a = cpu.read(ins, 0)?;
    let (result, flags, affected) = match ins.mnemonic() {
        Mnemonic::Shld | Mnemonic::Shrd => {
            let (src, count) = (cpu.read(ins, 1)?, cpu.read(ins, 2)?);
            alu::double_shift(ins.mnemonic() == Mnemonic::Shld, a, src, count, bits)
                .ok_or_else(|| Fault::unsupported("16-bit double shift count above 16"))?
        }
        mnemonic => {
            let kind = match mnemonic {
                Mnemonic::Shl | Mnemonic::Sal => Shift::Shl,
                Mnemonic::Shr => Shift::Shr,
                Mnemonic::Sar => Shift::Sar,
                Mnemonic::Rol => Shift::Rol,
                _ => Shift::Ror,
            };
            alu::shift(kind, a, cpu.read(ins, 1)?, bits)
        }
    };
    cpu.m.update_flags(affected, flags);
    // A zero count changes no flag, and leaves memory and 8/16-bit registers alone; a 32-bit
    // register is still written, which clears its upper half as on the processor. Memory keeps
    // its value but must still accept a write: the processor faults on a read-only destination
    // with a count of zero too.
    let register32 = ins.op_kind(0) == OpKind::Register && bits == 32;
    if affected == 0 && !register32 { cpu.check_writable(ins, 0) } else { cpu.write(ins, 0, result) }
}

pub const fn is_setcc(mnemonic: Mnemonic) -> bool {
    matches!(
        mnemonic,
        Mnemonic::Seta
            | Mnemonic::Setae
            | Mnemonic::Setb
            | Mnemonic::Setbe
            | Mnemonic::Sete
            | Mnemonic::Setg
            | Mnemonic::Setge
            | Mnemonic::Setl
            | Mnemonic::Setle
            | Mnemonic::Setne
            | Mnemonic::Setno
            | Mnemonic::Setnp
            | Mnemonic::Setns
            | Mnemonic::Seto
            | Mnemonic::Setp
            | Mnemonic::Sets
    )
}

pub const fn is_cmovcc(mnemonic: Mnemonic) -> bool {
    matches!(
        mnemonic,
        Mnemonic::Cmova
            | Mnemonic::Cmovae
            | Mnemonic::Cmovb
            | Mnemonic::Cmovbe
            | Mnemonic::Cmove
            | Mnemonic::Cmovg
            | Mnemonic::Cmovge
            | Mnemonic::Cmovl
            | Mnemonic::Cmovle
            | Mnemonic::Cmovne
            | Mnemonic::Cmovno
            | Mnemonic::Cmovnp
            | Mnemonic::Cmovns
            | Mnemonic::Cmovo
            | Mnemonic::Cmovp
            | Mnemonic::Cmovs
    )
}

pub fn conditional(cpu: &mut Cpu<'_, '_>, ins: &Instruction) -> Result<(), Fault> {
    let taken = cpu.m.condition(ins.condition_code());
    if is_setcc(ins.mnemonic()) {
        return cpu.write(ins, 0, u64::from(taken));
    }
    // `cmovcc` reads its source either way (a bad address faults) and a 32-bit destination is
    // zero-extended even when the condition is false.
    let source = cpu.read(ins, 1)?;
    let value = if taken { source } else { cpu.read(ins, 0)? };
    cpu.write(ins, 0, value)
}
