/*
 * XRef — Scalar floating-point semantics of the `run` interpreter
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! One f32 or f64 lane as SSE computes it with the default MXCSR (round to nearest even, no
//! flush to zero): the host's IEEE arithmetic for ordinary operands, and the x86 rules where IEEE
//! leaves a choice: a NaN operand gives the first NaN operand quieted, an invalid operation gives
//! the negative default NaN, `min`/`max` return the second operand on NaN or equal values.

use std::ops::{Add, Div, Mul, Sub};

use super::alu::{CF, PF, ZF, mask};

/// A float lane, read from and written to the low bits of a `u64`.
pub trait Fp:
    Copy + PartialOrd + Add<Output = Self> + Sub<Output = Self> + Mul<Output = Self> + Div<Output = Self>
{
    const WIDTH: u32;
    /// The quiet bit of a NaN.
    const QUIET: u64;
    /// The NaN an invalid operation produces (sign set).
    const DEFAULT_NAN: u64;
    fn from_raw(bits: u64) -> Self;
    fn raw(self) -> u64;
    fn nan(self) -> bool;
    fn root(self) -> Self;
    /// The value as an f64 (exact).
    fn wide(self) -> f64;
    fn rounded(self, mode: Rounding) -> Self;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rounding {
    Nearest,
    Down,
    Up,
    Zero,
}

impl Fp for f64 {
    const WIDTH: u32 = 64;
    const QUIET: u64 = 1 << 51;
    const DEFAULT_NAN: u64 = 0xfff8_0000_0000_0000;
    fn from_raw(bits: u64) -> Self {
        Self::from_bits(bits)
    }
    fn raw(self) -> u64 {
        self.to_bits()
    }
    fn nan(self) -> bool {
        self.is_nan()
    }
    fn root(self) -> Self {
        self.sqrt()
    }
    fn wide(self) -> f64 {
        self
    }
    fn rounded(self, mode: Rounding) -> Self {
        match mode {
            Rounding::Nearest => self.round_ties_even(),
            Rounding::Down => self.floor(),
            Rounding::Up => self.ceil(),
            Rounding::Zero => self.trunc(),
        }
    }
}

impl Fp for f32 {
    const WIDTH: u32 = 32;
    const QUIET: u64 = 1 << 22;
    const DEFAULT_NAN: u64 = 0xffc0_0000;
    fn from_raw(bits: u64) -> Self {
        Self::from_bits(u32::try_from(bits & mask(32)).unwrap_or(0))
    }
    fn raw(self) -> u64 {
        u64::from(self.to_bits())
    }
    fn nan(self) -> bool {
        self.is_nan()
    }
    fn root(self) -> Self {
        self.sqrt()
    }
    fn wide(self) -> f64 {
        f64::from(self)
    }
    fn rounded(self, mode: Rounding) -> Self {
        match mode {
            Rounding::Nearest => self.round_ties_even(),
            Rounding::Down => self.floor(),
            Rounding::Up => self.ceil(),
            Rounding::Zero => self.trunc(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Add,
    Sub,
    Mul,
    Div,
    Min,
    Max,
}

/// `a OP b` on raw lanes, `a` being the first (destination) operand.
pub fn binary<F: Fp>(op: Op, a: u64, b: u64) -> u64 {
    let (x, y) = (F::from_raw(a), F::from_raw(b));
    match op {
        Op::Min => return if x < y { a } else { b },
        Op::Max => return if x > y { a } else { b },
        _ => {}
    }
    if x.nan() {
        return a | F::QUIET;
    }
    if y.nan() {
        return b | F::QUIET;
    }
    let result = match op {
        Op::Add => x + y,
        Op::Sub => x - y,
        Op::Mul => x * y,
        _ => x / y,
    };
    if result.nan() { F::DEFAULT_NAN } else { result.raw() }
}

pub fn sqrt<F: Fp>(a: u64) -> u64 {
    let x = F::from_raw(a);
    if x.nan() {
        return a | F::QUIET;
    }
    if x < F::from_raw(0) {
        return F::DEFAULT_NAN;
    }
    x.root().raw()
}

/// `roundsd`/`roundss` with immediate `imm`: bit 2 selects MXCSR rounding (nearest even here),
/// otherwise bits 0..2 give the mode.
pub fn round<F: Fp>(a: u64, imm: u64) -> u64 {
    let x = F::from_raw(a);
    if x.nan() {
        return a | F::QUIET;
    }
    let mode = match imm & 7 {
        0 | 4..=7 => Rounding::Nearest,
        1 => Rounding::Down,
        2 => Rounding::Up,
        _ => Rounding::Zero,
    };
    x.rounded(mode).raw()
}

/// The `cmpsd`/`cmpss` predicate `imm` (0..8).
pub fn compare<F: Fp>(imm: u64, a: u64, b: u64) -> bool {
    let (x, y) = (F::from_raw(a), F::from_raw(b));
    let unordered = x.nan() || y.nan();
    match imm {
        0 => !unordered && x == y,
        1 => x < y,
        2 => x <= y,
        3 => unordered,
        4 => unordered || x != y,
        5 => unordered || x >= y,
        6 => unordered || x > y,
        _ => !unordered,
    }
}

/// ZF, PF and CF of `ucomisd`/`comisd` (OF, SF and AF clear).
pub fn comis<F: Fp>(a: u64, b: u64) -> u64 {
    let (x, y) = (F::from_raw(a), F::from_raw(b));
    if x.nan() || y.nan() {
        ZF | PF | CF
    } else if x < y {
        CF
    } else if x > y {
        0
    } else {
        ZF
    }
}

/// A float to a signed integer of `bits` (32 or 64), truncated or rounded to nearest even; NaN
/// and out-of-range values give the integer indefinite value (only the sign bit set).
pub fn to_int<F: Fp>(a: u64, bits: u32, truncate: bool) -> u64 {
    let indefinite = 1u64 << (bits - 1);
    let x = F::from_raw(a).wide();
    if x.is_nan() {
        return indefinite;
    }
    let r = if truncate { x.trunc() } else { x.round_ties_even() };
    let limit = if bits == 64 { 9_223_372_036_854_775_808.0 } else { 2_147_483_648.0 };
    if r >= limit || r < -limit {
        return indefinite;
    }
    #[allow(clippy::cast_possible_truncation)] // `r` is an integer within the range of i64
    let value = r as i64;
    value.cast_unsigned() & mask(bits)
}

/// A signed integer to the nearest float (ties to even), as `cvtsi2sd`/`cvtsi2ss` round.
#[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)] // the rounding is the semantics
pub fn from_int<F: Fp>(value: i64) -> u64 {
    if F::WIDTH == 64 { (value as f64).to_bits() } else { u64::from((value as f32).to_bits()) }
}

/// f32 to f64: exact; a NaN keeps its sign and payload and becomes quiet.
pub fn widen(a: u64) -> u64 {
    let x = f32::from_raw(a);
    if x.is_nan() {
        let sign = (a >> 31) & 1;
        return (sign << 63) | 0x7ff8_0000_0000_0000 | ((a & mask(22)) << 29);
    }
    f64::from(x).to_bits()
}

/// f64 to f32, rounded to nearest even; a NaN keeps its sign and the top of its payload.
pub fn narrow(a: u64) -> u64 {
    let x = f64::from_bits(a);
    if x.is_nan() {
        let sign = a >> 63;
        return (sign << 31) | 0x7fc0_0000 | ((a >> 29) & mask(22));
    }
    #[allow(clippy::cast_possible_truncation)] // the rounding is the semantics
    let narrowed = x as f32;
    u64::from(narrowed.to_bits())
}

/// Lane `i` of `width` bits of a 128-bit register.
pub fn lane(value: u128, i: u32, width: u32) -> u64 {
    u64::try_from((value >> (width * i)) & u128::from(mask(width))).unwrap_or(0)
}

/// `value` with lane `i` of `width` bits replaced by `lane`.
pub fn with_lane(value: u128, i: u32, width: u32, lane: u64) -> u128 {
    let m = u128::from(mask(width)) << (width * i);
    (value & !m) | ((u128::from(lane) << (width * i)) & m)
}
