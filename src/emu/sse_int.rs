/*
 * XRef — SSE bitwise, shuffle and packed-integer instructions of the `run` interpreter
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! The instructions that treat xmm registers as bits or integer lanes: `and`/`andn`/`or`/`xor`
//! (`ps`, `pd` and integer forms), unpacks, `shufpd`/`shufps`/`pshufd`, `padd`/`psub` on 32- and
//! 64-bit lanes, logical shifts, sign-bit masks and `pcmpeqb`/`pcmpeqd`.

use iced_x86::{Instruction, Mnemonic, OpKind};

use super::alu::mask;
use super::cpu::Cpu;
use super::fp::{lane, with_lane};
use super::sse::{is_xmm, src};
use super::stop::Fault;

pub const fn handles(mnemonic: Mnemonic) -> bool {
    use Mnemonic as M;
    matches!(
        mnemonic,
        M::Andpd
            | M::Andnpd
            | M::Orpd
            | M::Xorpd
            | M::Andps
            | M::Andnps
            | M::Orps
            | M::Xorps
            | M::Pand
            | M::Pandn
            | M::Por
            | M::Pxor
            | M::Unpcklpd
            | M::Unpckhpd
            | M::Unpcklps
            | M::Unpckhps
            | M::Punpckldq
            | M::Punpckhdq
            | M::Punpcklqdq
            | M::Punpckhqdq
            | M::Shufpd
            | M::Shufps
            | M::Pshufd
            | M::Paddq
            | M::Psubq
            | M::Paddd
            | M::Psubd
            | M::Psrlq
            | M::Psllq
            | M::Psrld
            | M::Pslld
            | M::Movmskpd
            | M::Movmskps
            | M::Pmovmskb
            | M::Pcmpeqb
            | M::Pcmpeqd
    )
}

/// `f(destination lane, source lane)` on every lane of `width` bits.
fn lanewise(dst: u128, other: u128, width: u32, f: impl Fn(u64, u64) -> u64) -> u128 {
    (0..128 / width).fold(0, |value, i| with_lane(value, i, width, f(lane(dst, i, width), lane(other, i, width))))
}

/// Interleave the low (or high) halves of `dst` and `other` in lanes of `width` bits.
fn unpack(dst: u128, other: u128, width: u32, high: bool) -> u128 {
    let half = 64 / width;
    let base = if high { half } else { 0 };
    (0..half).fold(0, |value, k| {
        let value = with_lane(value, 2 * k, width, lane(dst, base + k, width));
        with_lane(value, 2 * k + 1, width, lane(other, base + k, width))
    })
}

/// The sign bits of the lanes of `width` bits, lane 0 in bit 0.
fn sign_mask(value: u128, width: u32) -> u64 {
    (0..128 / width).fold(0, |bits, i| bits | ((lane(value, i, width) >> (width - 1)) << i))
}

fn shift(value: u128, width: u32, count: u64, left: bool) -> u128 {
    if count >= u64::from(width) {
        return 0;
    }
    let count = u32::try_from(count).unwrap_or(0);
    lanewise(value, 0, width, |a, _| if left { (a << count) & mask(width) } else { a >> count })
}

fn select(imm: u64, at: u32, bits: u32) -> u32 {
    u32::try_from((imm >> at) & mask(bits)).unwrap_or(0)
}

pub fn exec(cpu: &mut Cpu<'_, '_>, ins: &Instruction) -> Result<(), Fault> {
    use Mnemonic as M;
    let mnemonic = ins.mnemonic();
    if let M::Movmskpd | M::Movmskps | M::Pmovmskb = mnemonic {
        if !is_xmm(ins, 1) {
            return Err(Fault::unsupported(format!("{mnemonic:?} operands").to_lowercase()));
        }
        let width = match mnemonic {
            M::Movmskpd => 64,
            M::Movmskps => 32,
            _ => 8,
        };
        let bits = sign_mask(cpu.m.xmm(ins.op_register(1))?, width);
        return cpu.m.set(ins.op_register(0), bits);
    }
    let dst = cpu.m.xmm(ins.op_register(0))?;
    let imm = || ins.immediate(ins.op_count() - 1);
    let value = match mnemonic {
        M::Psrlq | M::Psllq | M::Psrld | M::Pslld => {
            let count = if ins.op_kind(1) == OpKind::Register || ins.op_kind(1) == OpKind::Memory {
                lane(src(cpu, ins, 1)?, 0, 64)
            } else {
                ins.immediate(1)
            };
            let width = if matches!(mnemonic, M::Psrlq | M::Psllq) { 64 } else { 32 };
            shift(dst, width, count, matches!(mnemonic, M::Psllq | M::Pslld))
        }
        _ => {
            let other = src(cpu, ins, 1)?;
            match mnemonic {
                M::Andpd | M::Andps | M::Pand => dst & other,
                M::Andnpd | M::Andnps | M::Pandn => !dst & other,
                M::Orpd | M::Orps | M::Por => dst | other,
                M::Xorpd | M::Xorps | M::Pxor => dst ^ other,
                M::Unpcklpd | M::Punpcklqdq => unpack(dst, other, 64, false),
                M::Unpckhpd | M::Punpckhqdq => unpack(dst, other, 64, true),
                M::Unpcklps | M::Punpckldq => unpack(dst, other, 32, false),
                M::Unpckhps | M::Punpckhdq => unpack(dst, other, 32, true),
                M::Shufpd => {
                    let low = lane(dst, select(imm(), 0, 1), 64);
                    with_lane(u128::from(low), 1, 64, lane(other, select(imm(), 1, 1), 64))
                }
                M::Shufps => (0..4).fold(0, |value, i| {
                    let from = if i < 2 { dst } else { other };
                    with_lane(value, i, 32, lane(from, select(imm(), 2 * i, 2), 32))
                }),
                M::Pshufd => {
                    (0..4).fold(0, |value, i| with_lane(value, i, 32, lane(other, select(imm(), 2 * i, 2), 32)))
                }
                M::Paddq => lanewise(dst, other, 64, u64::wrapping_add),
                M::Psubq => lanewise(dst, other, 64, u64::wrapping_sub),
                M::Paddd => lanewise(dst, other, 32, |a, b| a.wrapping_add(b) & mask(32)),
                M::Psubd => lanewise(dst, other, 32, |a, b| a.wrapping_sub(b) & mask(32)),
                M::Pcmpeqb | M::Pcmpeqd => {
                    let width = if mnemonic == M::Pcmpeqb { 8 } else { 32 };
                    lanewise(dst, other, width, |a, b| if a == b { mask(width) } else { 0 })
                }
                _ => return Err(Fault::unsupported(format!("{mnemonic:?}").to_lowercase())),
            }
        }
    };
    cpu.m.set_xmm(ins.op_register(0), value)
}
