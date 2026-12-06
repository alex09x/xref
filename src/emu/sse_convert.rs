/*
 * XRef — SSE conversions of the `run` interpreter
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Integer to float (`cvtsi2sd`/`cvtsi2ss` from 32- and 64-bit sources, `cvtdq2pd`,
//! `cvtdq2ps`), float to integer (`cvt(t)sd2si`/`cvt(t)ss2si` to 32- and 64-bit registers,
//! `cvttpd2dq`, `cvttps2dq`; NaN and overflow give the integer indefinite value) and between
//! widths (`cvtss2sd`, `cvtsd2ss`, `cvtps2pd`, `cvtpd2ps`).

use iced_x86::{Instruction, Mnemonic};

use super::alu::sext;
use super::cpu::{Cpu, width};
use super::fp::{self, Fp, lane, with_lane};
use super::sse::{is_xmm, src};
use super::stop::Fault;

pub const fn handles(mnemonic: Mnemonic) -> bool {
    matches!(
        mnemonic,
        Mnemonic::Cvtsi2sd
            | Mnemonic::Cvtsi2ss
            | Mnemonic::Cvttsd2si
            | Mnemonic::Cvtsd2si
            | Mnemonic::Cvttss2si
            | Mnemonic::Cvtss2si
            | Mnemonic::Cvtss2sd
            | Mnemonic::Cvtsd2ss
            | Mnemonic::Cvtdq2pd
            | Mnemonic::Cvtdq2ps
            | Mnemonic::Cvttpd2dq
            | Mnemonic::Cvttps2dq
            | Mnemonic::Cvtps2pd
            | Mnemonic::Cvtpd2ps
    )
}

/// Replace the low lane of `width` bits of the destination xmm with `value`.
fn merge_low(cpu: &mut Cpu<'_, '_>, ins: &Instruction, width: u32, value: u64) -> Result<(), Fault> {
    let merged = with_lane(cpu.m.xmm(ins.op_register(0))?, 0, width, value);
    cpu.m.set_xmm(ins.op_register(0), merged)
}

fn from_int<F: Fp>(cpu: &mut Cpu<'_, '_>, ins: &Instruction) -> Result<(), Fault> {
    let bits = width(ins, 1);
    let value = sext(cpu.read(ins, 1)?, bits).cast_signed();
    merge_low(cpu, ins, F::WIDTH, fp::from_int::<F>(value))
}

fn to_int<F: Fp>(cpu: &mut Cpu<'_, '_>, ins: &Instruction, truncate: bool) -> Result<(), Fault> {
    let bits = width(ins, 0);
    let value = fp::to_int::<F>(lane(src(cpu, ins, 1)?, 0, F::WIDTH), bits, truncate);
    cpu.m.set(ins.op_register(0), value)
}

/// Lanes `0..count` of `width_in` bits converted by `f` into lanes of `width_out` bits of a zeroed
/// register.
fn packed(
    cpu: &mut Cpu<'_, '_>,
    ins: &Instruction,
    (width_in, width_out, count): (u32, u32, u32),
    f: impl Fn(u64) -> u64,
) -> Result<(), Fault> {
    let source = src(cpu, ins, 1)?;
    let value = (0..count).fold(0, |value, i| with_lane(value, i, width_out, f(lane(source, i, width_in))));
    cpu.m.set_xmm(ins.op_register(0), value)
}

pub fn exec(cpu: &mut Cpu<'_, '_>, ins: &Instruction) -> Result<(), Fault> {
    let to_xmm =
        !matches!(ins.mnemonic(), Mnemonic::Cvttsd2si | Mnemonic::Cvtsd2si | Mnemonic::Cvttss2si | Mnemonic::Cvtss2si);
    if to_xmm != is_xmm(ins, 0) {
        return Err(Fault::unsupported(format!("{:?} operands", ins.mnemonic()).to_lowercase()));
    }
    let int32 = |value: u64| sext(value, 32).cast_signed();
    match ins.mnemonic() {
        Mnemonic::Cvtsi2sd => from_int::<f64>(cpu, ins),
        Mnemonic::Cvtsi2ss => from_int::<f32>(cpu, ins),
        Mnemonic::Cvttsd2si => to_int::<f64>(cpu, ins, true),
        Mnemonic::Cvtsd2si => to_int::<f64>(cpu, ins, false),
        Mnemonic::Cvttss2si => to_int::<f32>(cpu, ins, true),
        Mnemonic::Cvtss2si => to_int::<f32>(cpu, ins, false),
        Mnemonic::Cvtss2sd => {
            let value = fp::widen(lane(src(cpu, ins, 1)?, 0, 32));
            merge_low(cpu, ins, 64, value)
        }
        Mnemonic::Cvtsd2ss => {
            let value = fp::narrow(lane(src(cpu, ins, 1)?, 0, 64));
            merge_low(cpu, ins, 32, value)
        }
        Mnemonic::Cvtdq2pd => packed(cpu, ins, (32, 64, 2), |v| fp::from_int::<f64>(int32(v))),
        Mnemonic::Cvtdq2ps => packed(cpu, ins, (32, 32, 4), |v| fp::from_int::<f32>(int32(v))),
        Mnemonic::Cvttpd2dq => packed(cpu, ins, (64, 32, 2), |v| fp::to_int::<f64>(v, 32, true)),
        Mnemonic::Cvttps2dq => packed(cpu, ins, (32, 32, 4), |v| fp::to_int::<f32>(v, 32, true)),
        Mnemonic::Cvtps2pd => packed(cpu, ins, (32, 64, 2), fp::widen),
        Mnemonic::Cvtpd2ps => packed(cpu, ins, (64, 32, 2), fp::narrow),
        mnemonic => Err(Fault::unsupported(format!("{mnemonic:?}").to_lowercase())),
    }
}
