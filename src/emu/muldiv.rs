/*
 * XRef — Multiplication and division of the `run` interpreter
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! `mul`/`imul`/`div`/`idiv`. CF and OF of a multiply tell whether the product overflows its
//! low half; SF, ZF, AF and PF (undefined) are left as they were. A zero divisor or a quotient
//! that does not fit is a `divide_fault` stop.

use iced_x86::{Instruction, Mnemonic, Register};

use super::alu::{CF, OF, mask, sext};
use super::cpu::{Cpu, width};
use super::machine::{RAX, RDX};
use super::stop::{Fault, Reason};

/// Low and high halves of the implicit `rdx:rax` pair (`ah:al` for bytes).
const fn pair(cpu: &Cpu<'_, '_>, bits: u32) -> (u64, u64) {
    let (rax, rdx) = (cpu.m.gpr[RAX], cpu.m.gpr[RDX]);
    if bits == 8 { (rax & 0xff, (rax >> 8) & 0xff) } else { (rax & mask(bits), rdx & mask(bits)) }
}

fn set_pair(cpu: &mut Cpu<'_, '_>, bits: u32, low: u64, high: u64) -> Result<(), Fault> {
    match bits {
        8 => cpu.m.set(Register::AX, (low & 0xff) | ((high & 0xff) << 8)),
        16 => {
            cpu.m.set(Register::AX, low)?;
            cpu.m.set(Register::DX, high)
        }
        32 => {
            cpu.m.set(Register::EAX, low)?;
            cpu.m.set(Register::EDX, high)
        }
        _ => {
            cpu.m.gpr[RAX] = low;
            cpu.m.gpr[RDX] = high;
            Ok(())
        }
    }
}

fn low_high(product: u128, bits: u32) -> (u64, u64) {
    let low = u64::try_from(product & u128::from(mask(bits))).unwrap_or(0);
    let high = u64::try_from((product >> bits) & u128::from(mask(bits))).unwrap_or(0);
    (low, high)
}

fn signed(value: u64, bits: u32) -> i128 {
    i128::from(sext(value, bits).cast_signed())
}

/// The product of two operands of `bits`, unsigned or signed, and whether it overflows `bits`.
pub fn multiply(a: u64, b: u64, bits: u32, is_signed: bool) -> (u64, u64, bool) {
    if is_signed {
        let product = signed(a, bits) * signed(b, bits);
        let (low, high) = low_high(product.cast_unsigned(), bits);
        (low, high, signed(low, bits) != product)
    } else {
        let product = u128::from(a & mask(bits)) * u128::from(b & mask(bits));
        let (low, high) = low_high(product, bits);
        (low, high, high != 0)
    }
}

/// `high:low / divisor`: quotient and remainder, or `None` for a divide fault.
pub fn divide(high: u64, low: u64, divisor: u64, bits: u32, is_signed: bool) -> Option<(u64, u64)> {
    let m = mask(bits);
    if divisor & m == 0 {
        return None;
    }
    if is_signed {
        let dividend = (i128::from(high.cast_signed()) << bits) | i128::from(low & m);
        let dividend = (dividend << (128 - 2 * bits)) >> (128 - 2 * bits);
        let divisor = signed(divisor, bits);
        let quotient = dividend.checked_div(divisor)?;
        let limit = 1i128 << (bits - 1);
        if quotient < -limit || quotient >= limit {
            return None;
        }
        let remainder = dividend - quotient * divisor;
        let to_u64 = |value: i128| u64::try_from(value.cast_unsigned() & u128::from(m)).unwrap_or(0);
        Some((to_u64(quotient), to_u64(remainder)))
    } else {
        let dividend = (u128::from(high & m) << bits) | u128::from(low & m);
        let quotient = dividend / u128::from(divisor & m);
        let remainder = dividend % u128::from(divisor & m);
        let quotient = u64::try_from(quotient).ok().filter(|q| *q <= m)?;
        Some((quotient, u64::try_from(remainder).unwrap_or(0)))
    }
}

pub fn exec(cpu: &mut Cpu<'_, '_>, ins: &Instruction) -> Result<(), Fault> {
    let mnemonic = ins.mnemonic();
    let is_signed = matches!(mnemonic, Mnemonic::Imul | Mnemonic::Idiv);
    if mnemonic == Mnemonic::Imul && ins.op_count() > 1 {
        let bits = width(ins, 0);
        let (a, b) = if ins.op_count() == 3 {
            (cpu.read(ins, 1)?, cpu.read(ins, 2)?)
        } else {
            (cpu.read(ins, 0)?, cpu.read(ins, 1)?)
        };
        let (low, _, overflow) = multiply(a, b, bits, true);
        cpu.m.update_flags(CF | OF, if overflow { CF | OF } else { 0 });
        return cpu.write(ins, 0, low);
    }
    let bits = width(ins, 0);
    let operand = cpu.read(ins, 0)?;
    let (low, high) = pair(cpu, bits);
    if matches!(mnemonic, Mnemonic::Mul | Mnemonic::Imul) {
        let (product_low, product_high, overflow) = multiply(low, operand, bits, is_signed);
        cpu.m.update_flags(CF | OF, if overflow { CF | OF } else { 0 });
        return set_pair(cpu, bits, product_low, product_high);
    }
    let (high, low) = if bits == 8 {
        let ax = cpu.m.gpr[RAX] & 0xffff;
        (ax >> 8, ax & 0xff)
    } else {
        (high, low)
    };
    let (quotient, remainder) =
        divide(high, low, operand, bits, is_signed).ok_or_else(|| Fault::new(Reason::DivideFault))?;
    set_pair(cpu, bits, quotient, remainder)
}
