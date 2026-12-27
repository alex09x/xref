/*
 * XRef — AArch64 pseudo-C: what a function takes and gives back
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A function takes integers in `x0` to `x7` and numbers in floating point in `d0` to `d7`, and leaves its
//! result in `x0` or `d0` (#549). Its own instructions tell which: those it reads first, and the one it has
//! set last when it returns.

use std::collections::HashMap;
use std::ops::Range;

use yaxpeax_arm::armv8::a64::{Operand, SIMDSizeCode};

use super::super::decode::Kind;
use super::access::{Regs, gpr, is_store, operand_regs, simd};
use super::{Line, decode_function, is_call};
use crate::image::Image;

/// What a function returns.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Returned {
    #[default]
    Nothing,
    /// In `x0`: something other than a call writes it.
    Integer,
    /// In `d0` or `s0`, with its type.
    Float(&'static str),
}

/// What a call of a function passes, and what it gets back.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Signature {
    pub integers: usize,
    pub floats: usize,
    pub returned: Returned,
    /// The type of the result in `x0`, and how many low bits it has at most.
    pub ty: &'static str,
    pub bits: u8,
    /// The argument registers that it reads in whole.
    pub whole: Regs,
}

impl Signature {
    /// The argument registers that a call passes.
    pub const fn reads(self) -> Regs {
        ((1 << self.integers) - 1) | (((1 << self.floats) - 1) << 32)
    }
}

/// The signatures that are known, by the address of the function and how many calls deep it was reached: a
/// callee is read less far.
pub type SignatureCache = std::sync::Mutex<HashMap<(u64, usize), Signature>>;

/// How many callees deep a parameter that a function only passes on is looked for.
const DEPTH: usize = 4;

/// The signature of the function at `start`, with the arguments that its own calls pass on (a few calls deep).
/// None when no function of this file starts there.
pub fn of(image: &Image, start: u64) -> Option<Signature> {
    at(image, start, 0)
}

fn at(image: &Image, start: u64, depth: usize) -> Option<Signature> {
    let known = &image.metadata.arm64_signatures;
    if let Some(&known) = known.lock().ok()?.get(&(start, depth)) {
        return Some(known);
    }
    let function = image.function_at(start).filter(|f| f.start == start)?;
    let callee = |target: u64| if depth >= DEPTH { None } else { at(image, target, depth + 1) };
    let decoded = decode_function(image, function, &callee)?;
    let read = decoded.live_in.first().copied().unwrap_or(0);
    let count = |registers: u64| (64 - (registers & 0xff).leading_zeros()) as usize;
    let facts = super::types::Facts::of(&decoded);
    let long = |&n: &usize| read & (1 << n) != 0 && !matches!(facts.param_ty(n), "u32" | "i32");
    let found = Signature {
        integers: count(read),
        floats: count(read >> 32),
        returned: decoded.returned,
        ty: if decoded.returned == Returned::Integer { facts.return_ty() } else { "" },
        bits: decoded.result_bits,
        whole: (0..8).filter(long).fold(0, |set, n| set | 1 << n),
    };
    known.lock().ok()?.insert((start, depth), found);
    Some(found)
}

/// What `d0` holds on the way through a function.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Number {
    /// What the caller has put there.
    Entry,
    /// A result of this type that no store has taken since.
    Set(&'static str),
    /// 0.0 of either type.
    Zero,
    Gone,
}

/// The state at a place: whether `x0` has a result, and `d0`.
type Place = (bool, Number);

fn joined((x, d): Place, (other_x, other_d): Place) -> Place {
    let number = match (d, other_d) {
        (a, b) if a == b => a,
        (Number::Gone, _) | (_, Number::Gone) => Number::Gone,
        (Number::Set(ty), Number::Entry | Number::Zero) | (Number::Entry | Number::Zero, Number::Set(ty)) => {
            Number::Set(ty)
        }
        (Number::Zero, Number::Entry) | (Number::Entry, Number::Zero) => Number::Zero,
        _ => Number::Set("f64"),
    };
    (x || other_x, number)
}

fn step((mut x, mut d): Place, (lines, at): (&[Line], usize), callee: &dyn Fn(u64) -> Option<Signature>) -> Place {
    let line = &lines[at];
    if is_call(line) {
        let known = if let Kind::Call(target) = line.kind { callee(target) } else { None };
        return match known.map(|known| known.returned) {
            Some(Returned::Float(ty)) => (false, Number::Set(ty)),
            _ => (false, Number::Gone),
        };
    }
    if line.reads & gpr(0) != 0 {
        x = false;
    }
    let stores = line.instruction.as_ref().is_some_and(|instruction| is_store(instruction.opcode));
    if stores && line.reads & simd(0) != 0 {
        d = Number::Gone;
    }
    // `ldr d1, [x0], #8` moves an address on, and `subs x0, x0, #1; b.ne` counts.
    let tested = lines[at..].iter().take(8).any(|line| matches!(line.kind, Kind::CondJump(_)));
    let target = line.instruction.as_ref().is_none_or(|i| {
        operand_regs(&i.operands[0]) & gpr(0) != 0 && !(super::compare::sets_flags(i.opcode) && tested)
    });
    x |= line.writes & gpr(0) != 0 && target && !stores;
    if line.writes & simd(0) != 0 {
        let first = line.instruction.as_ref().map(|instruction| instruction.operands[0]);
        let zero = line.instruction.as_ref().is_some_and(super::floats::is_zero);
        d = match first {
            _ if zero => Number::Zero,
            Some(Operand::SIMDRegisterElements(..)) => {
                super::vectors::joined(lines, at).map_or(Number::Gone, Number::Set)
            }
            Some(Operand::SIMDRegister(SIMDSizeCode::D, _)) => Number::Set("f64"),
            Some(Operand::SIMDRegister(SIMDSizeCode::S, _)) => Number::Set("f32"),
            _ => Number::Gone,
        };
    }
    (x, d)
}

/// The type of the number that a function leaves in `d0` wherever it returns, if it does.
pub fn float_result(
    lines: &[Line],
    blocks: &[Range<usize>],
    range: &Range<u64>,
    callee: &dyn Fn(u64) -> Option<Signature>,
) -> Option<&'static str> {
    let mut entry: Vec<Option<Place>> = vec![None; blocks.len()];
    *entry.first_mut()? = Some((false, Number::Entry));
    let (mut queue, mut result) = (vec![0], None);
    let mut ends: Vec<Option<Place>> = vec![None; blocks.len()];
    while let Some(block) = queue.pop() {
        let start = entry[block].unwrap_or((false, Number::Gone));
        let body = &lines[blocks[block].clone()];
        let end = blocks[block].clone().fold(start, |place, at| step(place, (lines, at), callee));
        match body.last().map(|line| line.kind) {
            Some(Kind::Return) => ends[block] = Some(end),
            Some(Kind::Jump(target)) if !range.contains(&target) => {
                let number = callee(target).map_or(Number::Gone, |known| match known.returned {
                    Returned::Float(ty) => Number::Set(ty),
                    _ => Number::Gone,
                });
                ends[block] = Some((false, number));
            }
            _ => {}
        }
        for next in super::successors(lines, blocks, block, range) {
            let both = entry[next].map_or(end, |known| joined(known, end));
            if entry[next] != Some(both) {
                entry[next] = Some(both);
                queue.push(next);
            }
        }
    }
    let mut zero = false;
    for (x, number) in ends.into_iter().flatten() {
        match number {
            _ if x => return None,
            Number::Gone => return None,
            Number::Set(ty) => result = Some(if result.is_none_or(|known| known == ty) { ty } else { "f64" }),
            Number::Zero => zero = true,
            Number::Entry => {}
        }
    }
    result.or_else(|| zero.then_some("f64"))
}
