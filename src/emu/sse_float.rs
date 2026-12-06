/*
 * XRef — SSE floating-point arithmetic of the `run` interpreter
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! `add`/`sub`/`mul`/`div`/`sqrt`/`min`/`max` in their `sd`, `ss`, `pd` and `ps` forms, the
//! `cmp` predicates, `ucomis`/`comis`, `roundsd`/`roundss` and `haddpd`. A scalar form changes
//! the low lane and keeps the rest of the destination.

use iced_x86::{Instruction, Mnemonic};

use super::alu::{STATUS, mask};
use super::cpu::Cpu;
use super::fp::{self, Fp, Op, lane, with_lane};
use super::sse::{is_xmm, src};
use super::stop::Fault;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Arith(Op),
    Sqrt,
    Cmp,
    Round,
    Comis,
    Hadd,
}

/// The operation, the lane width and whether every lane is computed.
const fn classify(mnemonic: Mnemonic) -> Option<(Kind, u32, bool)> {
    use Mnemonic as M;
    let kind = match mnemonic {
        M::Addsd | M::Addss | M::Addpd | M::Addps => Kind::Arith(Op::Add),
        M::Subsd | M::Subss | M::Subpd | M::Subps => Kind::Arith(Op::Sub),
        M::Mulsd | M::Mulss | M::Mulpd | M::Mulps => Kind::Arith(Op::Mul),
        M::Divsd | M::Divss | M::Divpd | M::Divps => Kind::Arith(Op::Div),
        M::Minsd | M::Minss | M::Minpd | M::Minps => Kind::Arith(Op::Min),
        M::Maxsd | M::Maxss | M::Maxpd | M::Maxps => Kind::Arith(Op::Max),
        M::Sqrtsd | M::Sqrtss | M::Sqrtpd | M::Sqrtps => Kind::Sqrt,
        M::Cmpsd | M::Cmpss | M::Cmppd | M::Cmpps => Kind::Cmp,
        M::Roundsd | M::Roundss => Kind::Round,
        M::Ucomisd | M::Comisd | M::Ucomiss | M::Comiss => Kind::Comis,
        M::Haddpd => Kind::Hadd,
        _ => return None,
    };
    let (width, packed) = match mnemonic {
        M::Addsd
        | M::Subsd
        | M::Mulsd
        | M::Divsd
        | M::Minsd
        | M::Maxsd
        | M::Sqrtsd
        | M::Cmpsd
        | M::Roundsd
        | M::Ucomisd
        | M::Comisd => (64, false),
        M::Addss
        | M::Subss
        | M::Mulss
        | M::Divss
        | M::Minss
        | M::Maxss
        | M::Sqrtss
        | M::Cmpss
        | M::Roundss
        | M::Ucomiss
        | M::Comiss => (32, false),
        M::Addps | M::Subps | M::Mulps | M::Divps | M::Minps | M::Maxps | M::Sqrtps | M::Cmpps => (32, true),
        _ => (64, true),
    };
    Some((kind, width, packed))
}

pub const fn handles(mnemonic: Mnemonic) -> bool {
    classify(mnemonic).is_some()
}

pub fn exec(cpu: &mut Cpu<'_, '_>, ins: &Instruction) -> Result<(), Fault> {
    let Some((kind, width, packed)) = classify(ins.mnemonic()) else {
        return Err(Fault::unsupported(format!("{:?}", ins.mnemonic()).to_lowercase()));
    };
    if !is_xmm(ins, 0) {
        // The string `cmpsd` shares the mnemonic.
        return Err(Fault::unsupported(format!("{:?}", ins.mnemonic()).to_lowercase()));
    }
    if width == 64 { typed::<f64>(cpu, ins, kind, packed) } else { typed::<f32>(cpu, ins, kind, packed) }
}

fn typed<F: Fp>(cpu: &mut Cpu<'_, '_>, ins: &Instruction, kind: Kind, packed: bool) -> Result<(), Fault> {
    match kind {
        Kind::Arith(op) => lanes::<F>(cpu, ins, packed, |a, b| fp::binary::<F>(op, a, b)),
        Kind::Sqrt => lanes::<F>(cpu, ins, packed, |_, b| fp::sqrt::<F>(b)),
        Kind::Round => {
            let imm = ins.immediate(2);
            lanes::<F>(cpu, ins, packed, |_, b| fp::round::<F>(b, imm))
        }
        Kind::Cmp => {
            // Legacy SSE compares read only the low three bits of the predicate.
            let imm = ins.immediate(2) & 7;
            lanes::<F>(cpu, ins, packed, |a, b| if fp::compare::<F>(imm, a, b) { mask(F::WIDTH) } else { 0 })
        }
        Kind::Comis => {
            let a = lane(cpu.m.xmm(ins.op_register(0))?, 0, F::WIDTH);
            let b = lane(src(cpu, ins, 1)?, 0, F::WIDTH);
            cpu.m.update_flags(STATUS, fp::comis::<F>(a, b));
            Ok(())
        }
        Kind::Hadd => {
            let dst = cpu.m.xmm(ins.op_register(0))?;
            let other = src(cpu, ins, 1)?;
            // The high lane is the first operand: of two NaNs, its payload is the one kept.
            let sum = |v: u128| fp::binary::<F>(Op::Add, lane(v, 1, F::WIDTH), lane(v, 0, F::WIDTH));
            let value = with_lane(with_lane(0, 0, F::WIDTH, sum(dst)), 1, F::WIDTH, sum(other));
            cpu.m.set_xmm(ins.op_register(0), value)
        }
    }
}

/// Apply `f(destination lane, source lane)` to the low lane, or to every lane when `packed`.
fn lanes<F: Fp>(
    cpu: &mut Cpu<'_, '_>,
    ins: &Instruction,
    packed: bool,
    f: impl Fn(u64, u64) -> u64,
) -> Result<(), Fault> {
    let dst = cpu.m.xmm(ins.op_register(0))?;
    let other = src(cpu, ins, 1)?;
    let count = if packed { 128 / F::WIDTH } else { 1 };
    let value = (0..count)
        .fold(dst, |value, i| with_lane(value, i, F::WIDTH, f(lane(dst, i, F::WIDTH), lane(other, i, F::WIDTH))));
    cpu.m.set_xmm(ins.op_register(0), value)
}
