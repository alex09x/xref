/*
 * XRef — the IL integer operators the evaluator's inner loop runs without a name (#439)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! `fold::apply` reads an operator from its name each time, which is what a run of hundreds of
//! millions of instructions spends its time on. The operators here are the names read once.
//! Overflow checks stay with `fold::apply`, which is the definition of all of them.

// Arithmetic wraps and conversions truncate to the IL widths on purpose.
#![allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_possible_wrap)]

use super::fold::Const;
use super::runtime::Value;

/// An operator over two integers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Two {
    Add,
    Sub,
    Mul,
    Div,
    DivUn,
    Rem,
    RemUn,
    And,
    Or,
    Xor,
    Shl,
    Shr,
    ShrUn,
    Ceq,
    Cgt,
    CgtUn,
    Clt,
    CltUn,
}

/// An operator over one integer; a conversion is named by its target.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum One {
    Neg,
    Not,
    I1,
    U1,
    I2,
    U2,
    /// `conv.i4` and `conv.u4` keep the same 32 bits.
    I4,
    I8,
    U8,
}

impl Two {
    pub fn named(name: &str) -> Option<Self> {
        Some(match name {
            "add" => Self::Add,
            "sub" => Self::Sub,
            "mul" => Self::Mul,
            "div" => Self::Div,
            "div.un" => Self::DivUn,
            "rem" => Self::Rem,
            "rem.un" => Self::RemUn,
            "and" => Self::And,
            "or" => Self::Or,
            "xor" => Self::Xor,
            "shl" => Self::Shl,
            "shr" => Self::Shr,
            "shr.un" => Self::ShrUn,
            "ceq" => Self::Ceq,
            "cgt" => Self::Cgt,
            "cgt.un" => Self::CgtUn,
            "clt" => Self::Clt,
            "clt.un" => Self::CltUn,
            _ => return None,
        })
    }

    /// The comparison the two-operand branch `name` makes, and whether it jumps when that fails.
    pub fn branch(name: &str) -> Option<(Self, bool)> {
        Some(match name.strip_suffix(".s").unwrap_or(name) {
            "beq" => (Self::Ceq, false),
            "bne.un" => (Self::Ceq, true),
            "bgt" => (Self::Cgt, false),
            "bgt.un" => (Self::CgtUn, false),
            "blt" => (Self::Clt, false),
            "blt.un" => (Self::CltUn, false),
            "bge" => (Self::Clt, true),
            "bge.un" => (Self::CltUn, true),
            "ble" => (Self::Cgt, true),
            "ble.un" => (Self::CgtUn, true),
            _ => return None,
        })
    }

    /// The result, or `None` where the operands are of different widths, a shift is out of range or
    /// a division throws.
    #[inline]
    pub fn of(self, left: Const, right: Const) -> Option<Const> {
        if matches!(self, Self::Shl | Self::Shr | Self::ShrUn) {
            let bits = if matches!(left, Const::I32(_)) { 32 } else { 64 };
            let amount = u32::try_from(right.wide()).ok().filter(|&amount| amount < bits)?;
            return Some(match (left, self) {
                (Const::I32(value), Self::Shl) => Const::I32(value << amount),
                (Const::I32(value), Self::Shr) => Const::I32(value >> amount),
                (Const::I32(value), _) => Const::I32(((value as u32) >> amount) as i32),
                (Const::I64(value), Self::Shl) => Const::I64(value << amount),
                (Const::I64(value), Self::Shr) => Const::I64(value >> amount),
                (Const::I64(value), _) => Const::I64(((value as u64) >> amount) as i64),
            });
        }
        let truth = |holds: bool| Const::I32(i32::from(holds));
        Some(match (left, right) {
            (Const::I32(a), Const::I32(b)) => match self {
                Self::Add => Const::I32(a.wrapping_add(b)),
                Self::Sub => Const::I32(a.wrapping_sub(b)),
                Self::Mul => Const::I32(a.wrapping_mul(b)),
                Self::Div => Const::I32(a.checked_div(b)?),
                Self::DivUn => Const::I32((a as u32).checked_div(b as u32)? as i32),
                Self::Rem if b == 0 => return None,
                Self::Rem => Const::I32(a.wrapping_rem(b)),
                Self::RemUn => Const::I32((a as u32).checked_rem(b as u32)? as i32),
                Self::And => Const::I32(a & b),
                Self::Or => Const::I32(a | b),
                Self::Xor => Const::I32(a ^ b),
                Self::Ceq => truth(a == b),
                Self::Cgt => truth(a > b),
                Self::CgtUn => truth(a as u32 > b as u32),
                Self::Clt => truth(a < b),
                Self::CltUn => truth((a as u32) < b as u32),
                Self::Shl | Self::Shr | Self::ShrUn => return None,
            },
            (Const::I64(a), Const::I64(b)) => match self {
                Self::Add => Const::I64(a.wrapping_add(b)),
                Self::Sub => Const::I64(a.wrapping_sub(b)),
                Self::Mul => Const::I64(a.wrapping_mul(b)),
                Self::Div => Const::I64(a.checked_div(b)?),
                Self::DivUn => Const::I64((a as u64).checked_div(b as u64)? as i64),
                Self::Rem if b == 0 => return None,
                Self::Rem => Const::I64(a.wrapping_rem(b)),
                Self::RemUn => Const::I64((a as u64).checked_rem(b as u64)? as i64),
                Self::And => Const::I64(a & b),
                Self::Or => Const::I64(a | b),
                Self::Xor => Const::I64(a ^ b),
                Self::Ceq => truth(a == b),
                Self::Cgt => truth(a > b),
                Self::CgtUn => truth(a as u64 > b as u64),
                Self::Clt => truth(a < b),
                Self::CltUn => truth((a as u64) < b as u64),
                Self::Shl | Self::Shr | Self::ShrUn => return None,
            },
            _ => return None,
        })
    }
}

impl One {
    /// Whether it is a conversion, which takes a floating-point value too.
    pub const fn converts(self) -> bool {
        !matches!(self, Self::Neg | Self::Not)
    }

    pub fn named(name: &str) -> Option<Self> {
        Some(match name {
            "neg" => Self::Neg,
            "not" => Self::Not,
            "conv.i1" => Self::I1,
            "conv.u1" => Self::U1,
            "conv.i2" => Self::I2,
            "conv.u2" => Self::U2,
            "conv.i4" | "conv.u4" => Self::I4,
            "conv.i8" => Self::I8,
            "conv.u8" => Self::U8,
            _ => return None,
        })
    }

    #[inline]
    pub const fn of(self, value: Const) -> Const {
        let wide = value.wide();
        match (self, value) {
            (Self::Neg, Const::I32(value)) => Const::I32(value.wrapping_neg()),
            (Self::Neg, Const::I64(value)) => Const::I64(value.wrapping_neg()),
            (Self::Not, Const::I32(value)) => Const::I32(!value),
            (Self::Not, Const::I64(value)) => Const::I64(!value),
            (Self::I1, _) => Const::I32(wide as i8 as i32),
            (Self::U1, _) => Const::I32(wide as u8 as i32),
            (Self::I2, _) => Const::I32(wide as i16 as i32),
            (Self::U2, _) => Const::I32(wide as u16 as i32),
            (Self::I4, _) => Const::I32(wide as i32),
            (Self::I8, _) => Const::I64(wide),
            // `conv.u8` of a 32-bit value zero-extends it.
            (Self::U8, _) => Const::I64(value.unsigned() as i64),
        }
    }
}

/// A conversion to floating point.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Real {
    /// `conv.r.un`: an integer read as unsigned.
    Unsigned,
    Double,
    Single,
}

impl Real {
    pub fn named(name: &str) -> Option<Self> {
        Some(match name {
            "conv.r.un" => Self::Unsigned,
            "conv.r8" => Self::Double,
            "conv.r4" => Self::Single,
            _ => return None,
        })
    }

    #[allow(clippy::cast_precision_loss)] // As the IL converts.
    pub fn of(self, value: &Value) -> Option<f64> {
        let wide = match *value {
            Value::Int(value) if self == Self::Unsigned => value.unsigned() as f64,
            Value::Int(value) => value.wide() as f64,
            Value::Float(bits) => f64::from_bits(bits),
            _ => return None,
        };
        Some(if self == Self::Single { f64::from(wide as f32) } else { wide })
    }
}

/// The integer part of `value` as a 64-bit constant for an integer `conv.*` to narrow; `None`
/// when it has none or does not fit, where the IL's result is unspecified.
pub fn from_float(value: f64) -> Option<Const> {
    let whole = value.trunc();
    if !whole.is_finite() || whole < -(2_f64.powi(63)) || whole >= 2_f64.powi(64) {
        return None;
    }
    Some(Const::I64(if whole < 0.0 { whole as i64 } else { (whole as u64).cast_signed() }))
}

#[cfg(test)]
mod tests {
    use super::super::fold::{Const, apply};
    use super::super::runtime::Value;
    use super::{One, Real, Two, from_float};

    /// Values at the edges of each width, in both widths.
    fn values() -> Vec<Const> {
        let narrow = [0, 1, 2, 31, 32, 63, 64, 127, 128, 255, 256, 32767, 65535, i32::MAX, i32::MIN, -1, -2, -128];
        let wide = [i64::MIN, i64::MAX, 1 << 31, 1 << 32, (1 << 32) - 1, -(1 << 31) - 1];
        narrow
            .into_iter()
            .flat_map(|value| [Const::I32(value), Const::I64(value.into())])
            .chain(wide.into_iter().map(Const::I64))
            .collect()
    }

    #[test]
    fn operators_read_once_compute_what_their_names_do() {
        let two = [
            "add", "sub", "mul", "div", "div.un", "rem", "rem.un", "and", "or", "xor", "shl", "shr", "shr.un", "ceq",
            "cgt", "cgt.un", "clt", "clt.un",
        ];
        let one =
            ["neg", "not", "conv.i1", "conv.u1", "conv.i2", "conv.u2", "conv.i4", "conv.u4", "conv.i8", "conv.u8"];
        for left in values() {
            for name in one {
                assert_eq!(One::named(name).map(|op| op.of(left)), apply(name, &[left]), "{name} {left:?}");
            }
            for right in values() {
                for name in two {
                    let read = Two::named(name).and_then(|op| op.of(left, right));
                    assert_eq!(read, apply(name, &[left, right]), "{left:?} {name} {right:?}");
                }
            }
        }
        // An overflow check stays with its name.
        assert_eq!(Two::named("add.ovf").or_else(|| Two::named("mul.ovf.un")), None);
        assert_eq!(One::named("conv.ovf.u1").or_else(|| One::named("conv.i")), None);
    }

    #[test]
    fn a_branch_is_a_comparison_and_the_side_it_jumps_on() {
        assert_eq!(Two::branch("bge.s"), Some((Two::Clt, true)));
        assert_eq!(Two::branch("bne.un"), Some((Two::Ceq, true)));
        assert_eq!(Two::branch("br.s"), None);
    }

    #[test]
    fn an_integer_through_a_double_and_back_keeps_its_value() {
        // `conv.r.un; conv.r8; conv.u4` of 0xffffffff, as an obfuscator's decryption loop writes it.
        let wide = Real::Unsigned
            .of(&Value::Int(Const::I32(-1)))
            .and_then(|value| Real::Double.of(&Value::Float(value.to_bits())));
        assert_eq!(wide, Some(4_294_967_295.0));
        let back = wide.and_then(from_float).and_then(|value| apply("conv.u4", &[value]));
        assert_eq!(back, Some(Const::I32(-1)));
        // Read signed, -1 is -1.0; a fraction truncates; a value with no integer part stops.
        assert_eq!(Real::Double.of(&Value::Int(Const::I32(-1))), Some(-1.0));
        assert_eq!(from_float(2.75), Some(Const::I64(2)));
        assert_eq!(from_float(f64::NAN), None);
    }
}
