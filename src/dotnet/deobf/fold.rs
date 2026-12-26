/*
 * XRef — constant folding of IL integer arithmetic in its own widths and wrapping rules (#371)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! IL integer arithmetic runs on 32-bit and 64-bit stack values and wraps unless an `.ovf` form
//! asks for a check. Folding computes the same thing in the same width: `((a - b) ^ c)` over
//! literals becomes one literal. A 64-bit literal prints with an `L` suffix so its width survives
//! as text in the lifter's expression stack.

// Folding truncates to the IL widths on purpose.
#![allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_possible_wrap)]

/// An integer on the IL evaluation stack.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Const {
    I32(i32),
    I64(i64),
}

impl Const {
    /// The value as C# writes it: `-5`, `4294967344L`.
    pub fn text(self) -> String {
        match self {
            Self::I32(value) => value.to_string(),
            Self::I64(value) => format!("{value}L"),
        }
    }

    /// The value sign-extended to 64 bits.
    pub const fn wide(self) -> i64 {
        match self {
            Self::I32(value) => value as i64,
            Self::I64(value) => value,
        }
    }

    /// The value's bits read as unsigned in its own width.
    pub const fn unsigned(self) -> u64 {
        match self {
            Self::I32(value) => value as u32 as u64,
            Self::I64(value) => value as u64,
        }
    }

    /// Whether the value is not zero.
    pub const fn truth(self) -> bool {
        self.wide() != 0
    }
}

/// The literal `text` is, as the lifter prints literals.
pub fn literal(text: &str) -> Option<Const> {
    if let Some(digits) = text.strip_suffix('L') {
        return digits.parse().ok().map(Const::I64);
    }
    text.parse().ok().map(Const::I32)
}

/// The text a `ldc` instruction pushes: a 64-bit constant keeps its width with an `L`.
pub fn ldc_text(name: &str, value: i64) -> String {
    if name == "ldc.i8" { Const::I64(value).text() } else { value.to_string() }
}

/// Whether `name` is an operator folding handles, with its operand count.
pub fn arity(name: &str) -> Option<usize> {
    if binary_kind(name).is_some() {
        return Some(2);
    }
    (matches!(name, "neg" | "not") || name.starts_with("conv.")).then_some(1)
}

fn binary_kind(name: &str) -> Option<&str> {
    let plain = name.strip_suffix(".un").unwrap_or(name);
    let plain = plain.strip_suffix(".ovf").unwrap_or(plain);
    matches!(
        plain,
        "add" | "sub" | "mul" | "div" | "rem" | "and" | "or" | "xor" | "shl" | "shr" | "ceq" | "cgt" | "clt"
    )
    .then_some(plain)
}

/// The operator `name` applied to literals: binary operands are `[left, right]`.
pub fn apply(name: &str, operands: &[Const]) -> Option<Const> {
    match operands {
        [left, right] => binary(name, *left, *right),
        [value] if name == "neg" => Some(match *value {
            Const::I32(v) => Const::I32(v.wrapping_neg()),
            Const::I64(v) => Const::I64(v.wrapping_neg()),
        }),
        [value] if name == "not" => Some(match *value {
            Const::I32(v) => Const::I32(!v),
            Const::I64(v) => Const::I64(!v),
        }),
        [value] => convert(name, *value),
        _ => None,
    }
}

/// Fold the operator `name` over the literal texts on top of `stack`, in place; whether it folded.
pub fn fold_texts<T: AsRef<str> + From<String>>(name: &str, stack: &mut Vec<T>) -> bool {
    let Some(count) = arity(name) else { return false };
    let Some(start) = stack.len().checked_sub(count) else { return false };
    let Some(operands) = stack[start..].iter().map(|text| literal(text.as_ref())).collect::<Option<Vec<_>>>() else {
        return false;
    };
    let Some(result) = apply(name, &operands) else { return false };
    stack.truncate(start);
    stack.push(result.text().into());
    true
}

/// A two-operand operator; `None` for mixed widths, a division by zero or a failed overflow check.
fn binary(name: &str, left: Const, right: Const) -> Option<Const> {
    let op = binary_kind(name)?;
    let unsigned = name.rsplit('.').next() == Some("un");
    let checked = name.contains(".ovf");
    if op == "shl" || op == "shr" {
        let bits = if matches!(left, Const::I32(_)) { 32 } else { 64 };
        let amount = u32::try_from(right.wide()).ok().filter(|&amount| amount < bits)?;
        return Some(match (left, op, unsigned) {
            (Const::I32(v), "shl", _) => Const::I32(v << amount),
            (Const::I32(v), _, false) => Const::I32(v >> amount),
            (Const::I32(v), _, true) => Const::I32(((v as u32) >> amount) as i32),
            (Const::I64(v), "shl", _) => Const::I64(v << amount),
            (Const::I64(v), _, false) => Const::I64(v >> amount),
            (Const::I64(v), _, true) => Const::I64(((v as u64) >> amount) as i64),
        });
    }
    let wide = matches!(left, Const::I64(_));
    if wide != matches!(right, Const::I64(_)) {
        return None;
    }
    if matches!(op, "ceq" | "cgt" | "clt") {
        let order = if unsigned { left.unsigned().cmp(&right.unsigned()) } else { left.wide().cmp(&right.wide()) };
        let holds = match op {
            "ceq" => order.is_eq(),
            "cgt" => order.is_gt(),
            _ => order.is_lt(),
        };
        return Some(Const::I32(i32::from(holds)));
    }
    let (a, b) = (left.wide(), right.wide());
    let (ua, ub) = (left.unsigned(), right.unsigned());
    // Signed and unsigned results as 128-bit numbers, then a check of the width they must fit.
    let exact: i128 = match (op, unsigned) {
        ("add", false) => i128::from(a) + i128::from(b),
        ("add", true) => i128::from(ua) + i128::from(ub),
        ("sub", false) => i128::from(a) - i128::from(b),
        ("sub", true) => i128::from(ua) - i128::from(ub),
        ("mul", false) => i128::from(a) * i128::from(b),
        ("mul", true) => i128::from(ua) * i128::from(ub),
        ("div", false) if b != 0 => i128::from(a) / i128::from(b),
        ("div", true) => i128::from(ua.checked_div(ub)?),
        ("rem", false) if b != 0 => i128::from(a) % i128::from(b),
        ("rem", true) => i128::from(ua.checked_rem(ub)?),
        ("and", _) => i128::from(a & b),
        ("or", _) => i128::from(a | b),
        ("xor", _) => i128::from(a ^ b),
        _ => return None,
    };
    // Signed division of the most negative value by -1 overflows and throws.
    if op == "div" && !unsigned && b == -1 && a == if wide { i64::MIN } else { i64::from(i32::MIN) } {
        return None;
    }
    if checked {
        let fits = match (wide, unsigned) {
            (false, false) => i32::try_from(exact).is_ok(),
            (false, true) => u32::try_from(exact).is_ok(),
            (true, false) => i64::try_from(exact).is_ok(),
            (true, true) => u64::try_from(exact).is_ok(),
        };
        if !fits {
            return None;
        }
    }
    Some(if wide { Const::I64(exact as i64) } else { Const::I32(exact as i32) })
}

/// A `conv.*` instruction; the native-size and floating-point ones do not fold.
fn convert(name: &str, value: Const) -> Option<Const> {
    let (checked, target) = match name.strip_prefix("conv.ovf.") {
        Some(target) => (true, target),
        None => (false, name.strip_prefix("conv.")?),
    };
    // `conv.ovf.T.un` reads its operand as unsigned; plain `conv` reads it signed.
    let (source_unsigned, target) = target.strip_suffix(".un").map_or((false, target), |plain| (true, plain));
    let exact = if source_unsigned { i128::from(value.unsigned()) } else { i128::from(value.wide()) };
    let (low, high, wide): (i128, i128, bool) = match target {
        "i1" => (i8::MIN.into(), i8::MAX.into(), false),
        "u1" => (0, u8::MAX.into(), false),
        "i2" => (i16::MIN.into(), i16::MAX.into(), false),
        "u2" => (0, u16::MAX.into(), false),
        "i4" => (i32::MIN.into(), i32::MAX.into(), false),
        "u4" => (0, u32::MAX.into(), false),
        "i8" => (i64::MIN.into(), i64::MAX.into(), true),
        "u8" => (0, u64::MAX.into(), true),
        _ => return None,
    };
    if checked && !(low..=high).contains(&exact) {
        return None;
    }
    // `conv.u8` of a 32-bit value zero-extends it; every other conversion sign-extends.
    let exact = if target == "u8" && matches!(value, Const::I32(_)) { i128::from(value.unsigned()) } else { exact };
    Some(match target {
        "i1" => Const::I32(i32::from(exact as i8)),
        "u1" => Const::I32(i32::from(exact as u8)),
        "i2" => Const::I32(i32::from(exact as i16)),
        "u2" => Const::I32(i32::from(exact as u16)),
        _ if wide => Const::I64(exact as i64),
        _ => Const::I32(exact as i32),
    })
}

#[cfg(test)]
mod tests {
    use super::{Const, apply, fold_texts, literal};

    #[test]
    fn dotnet_folding_wraps_in_the_il_width() {
        let fold = |name: &str, texts: &[&str]| {
            let mut stack: Vec<String> = texts.iter().map(|&t| t.to_owned()).collect();
            fold_texts(name, &mut stack).then(|| stack.join(" "))
        };
        assert_eq!(fold("sub", &["1443", "496"]).as_deref(), Some("947"));
        assert_eq!(fold("xor", &["947", "44"]).as_deref(), Some("927"));
        assert_eq!(fold("add", &["2147483647", "1"]).as_deref(), Some("-2147483648"));
        assert_eq!(fold("add.ovf", &["2147483647", "1"]), None);
        assert_eq!(fold("shl", &["-6", "2"]).as_deref(), Some("-24"));
        assert_eq!(fold("shr.un", &["-1", "28"]).as_deref(), Some("15"));
        assert_eq!(fold("not", &["5"]).as_deref(), Some("-6"));
        assert_eq!(fold("conv.u1", &["511"]).as_deref(), Some("255"));
        assert_eq!(fold("conv.i8", &["48"]).as_deref(), Some("48L"));
        assert_eq!(fold("conv.u8", &["-1"]).as_deref(), Some("4294967295L"));
        assert_eq!(fold("xor", &["4294967296L", "48L"]).as_deref(), Some("4294967344L"));
        assert_eq!(fold("div", &["7", "0"]), None);
        assert_eq!(fold("xor", &["x", "1"]), None);
        assert_eq!(fold("add", &["1", "1L"]), None);
        assert_eq!(apply("cgt.un", &[Const::I32(-1), Const::I32(1)]), Some(Const::I32(1)));
        assert_eq!(apply("div", &[Const::I32(i32::MIN), Const::I32(-1)]), None);
        assert_eq!(literal("12L"), Some(Const::I64(12)));
    }
}
