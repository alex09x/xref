/*
 * XRef — Bit tests and bit scans of the `run` interpreter
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! `bt`/`bts`/`btr`/`btc` (a register bit offset into memory addresses the bit string beyond the
//! operand), `bsf`/`bsr` (a zero source sets ZF and keeps the destination), `popcnt`, `lzcnt` and
//! `tzcnt`. Flags the manuals leave undefined keep their value.

use iced_x86::{Instruction, Mnemonic, OpKind};

use super::alu::{CF, STATUS, ZF, mask, sext};
use super::cpu::{Cpu, width};
use super::stop::Fault;

pub fn exec(cpu: &mut Cpu<'_, '_>, ins: &Instruction) -> Result<(), Fault> {
    match ins.mnemonic() {
        Mnemonic::Bt | Mnemonic::Bts | Mnemonic::Btr | Mnemonic::Btc => bit_test(cpu, ins),
        mnemonic => scan(cpu, ins, mnemonic),
    }
}

fn bit_test(cpu: &mut Cpu<'_, '_>, ins: &Instruction) -> Result<(), Fault> {
    let bits = width(ins, 0);
    let offset = cpu.read(ins, 1)?;
    let (place, bit) = if ins.op_kind(0) == OpKind::Memory && ins.op_kind(1) == OpKind::Register {
        // The signed offset selects a word of the bit string: `bits`-wide words from the operand.
        let signed = sext(offset, bits).cast_signed();
        let word = signed.div_euclid(i64::from(bits));
        let delta = word.wrapping_mul(i64::from(bits / 8)).cast_unsigned();
        (Some(cpu.address(ins)?.wrapping_add(delta)), u32::try_from(signed.rem_euclid(i64::from(bits))).unwrap_or(0))
    } else {
        (None, u32::try_from(offset & u64::from(bits - 1)).unwrap_or(0))
    };
    let value = match place {
        Some(addr) => cpu.mem.read(addr, bits)?,
        None => cpu.read(ins, 0)?,
    };
    let set = (value >> bit) & 1 == 1;
    cpu.m.update_flags(CF, if set { CF } else { 0 });
    let updated = match ins.mnemonic() {
        Mnemonic::Bts => value | (1 << bit),
        Mnemonic::Btr => value & !(1 << bit),
        Mnemonic::Btc => value ^ (1 << bit),
        _ => return Ok(()),
    };
    match place {
        Some(addr) => cpu.mem.write(addr, bits, updated),
        None => cpu.write(ins, 0, updated),
    }
}

fn scan(cpu: &mut Cpu<'_, '_>, ins: &Instruction, mnemonic: Mnemonic) -> Result<(), Fault> {
    let bits = width(ins, 0);
    let source = cpu.read(ins, 1)? & mask(bits);
    let zero = source == 0;
    let width = u64::from(bits);
    match mnemonic {
        Mnemonic::Bsf | Mnemonic::Bsr => {
            cpu.m.update_flags(ZF, if zero { ZF } else { 0 });
            if zero {
                return Ok(());
            }
            let index = if mnemonic == Mnemonic::Bsf {
                u64::from(source.trailing_zeros())
            } else {
                63 - u64::from(source.leading_zeros())
            };
            cpu.write(ins, 0, index)
        }
        Mnemonic::Popcnt => {
            cpu.m.update_flags(STATUS, if zero { ZF } else { 0 });
            cpu.write(ins, 0, u64::from(source.count_ones()))
        }
        Mnemonic::Lzcnt | Mnemonic::Tzcnt => {
            let count = if zero {
                width
            } else if mnemonic == Mnemonic::Tzcnt {
                u64::from(source.trailing_zeros())
            } else {
                u64::from(source.leading_zeros()) - (64 - width)
            };
            let flags = if zero { CF } else { 0 } | if count == 0 { ZF } else { 0 };
            cpu.m.update_flags(CF | ZF, flags);
            cpu.write(ins, 0, count)
        }
        _ => Err(Fault::unsupported(format!("{mnemonic:?}"))),
    }
}
