/*
 * XRef — what C makes of the operands of a comparison
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A processor compares two registers of one width, with or without a sign. C looks at the types: it
//! computes a sum of bytes as an `int`, and compares two `int`s with a sign. `add r8b, 0xe0; cmp r8b,
//! 0x5e; ja` is `(u8)(c + 224) > 94`: without the cast it is true for every letter. The 32-bit test of a
//! digit is `(u32)(c - 48) <= 9`. This module says where a listing needs such a cast.

use std::collections::HashMap;

use crate::cond::trim_parens;

/// The operators that keep the types of numbers.
const ARITHMETIC: [&str; 10] = [" + ", " - ", " * ", " << ", " >> ", " / ", " % ", " & ", " | ", " ^ "];
const TESTS: [&str; 8] = [" == ", " != ", " < ", " > ", " <= ", " >= ", " && ", " || "];

/// The operands of `text` outside of its brackets, each with the operator in front of it.
fn terms<'a>(text: &'a str, operators: &[&'static str]) -> Vec<(&'static str, &'a str)> {
    let (mut found, mut start, mut depth, mut before) = (Vec::new(), 0, 0i32, "");
    for (at, byte) in text.bytes().enumerate() {
        depth += i32::from(matches!(byte, b'(' | b'[')) - i32::from(matches!(byte, b')' | b']'));
        if depth == 0
            && byte == b' '
            && let Some(op) = operators.iter().find(|op| text[at..].starts_with(**op))
        {
            found.push((before, &text[start..at]));
            (start, before) = (at + op.len(), *op);
        }
    }
    found.push((before, text.get(start..).unwrap_or_default()));
    found
}

/// Whether `text` is arithmetic that can leave the width of its operands.
pub fn is_sum(text: &str) -> bool {
    let inner = trim_parens(text);
    let negated = inner.strip_prefix(['-', '~']).is_some_and(|rest| !rest.starts_with(|c: char| c.is_ascii_digit()));
    !inner.contains('"') && (negated || terms(inner, &ARITHMETIC[..4]).len() > 1)
}

/// `text` as a value of `bits` bits.
pub fn fit(text: &str, bits: u8) -> String {
    cast(text, "u", bits)
}

/// `text` with a cast to the type `kind` (`u` or `i`) of `bits` bits.
pub fn cast(text: &str, kind: &str, bits: u8) -> String {
    let inner = trim_parens(text);
    let grouped = inner.contains(' ') && !is_primary(inner) || is_sum(inner);
    if grouped { format!("({kind}{bits})({inner})") } else { format!("({kind}{bits}){inner}") }
}

/// Whether `text` is one operand: a cast in front of it reaches to its end.
fn is_primary(text: &str) -> bool {
    terms(text, &ARITHMETIC).len() == 1 && terms(text, &TESTS).len() == 1 && !text.contains(" ? ")
}

/// `text` as an operand of a comparison: without its brackets when C takes it as a whole there.
pub fn compared(text: &str) -> &str {
    let inner = trim_parens(text);
    let loose = [" & ", " | ", " ^ ", " ? "];
    if terms(inner, &loose).len() == 1 && terms(inner, &TESTS).len() == 1 { inner } else { text }
}

/// `value` without the cast that a store of `bits` bits makes itself.
pub fn stored(value: &str, bits: usize) -> &str {
    let inner = value.strip_prefix(&format!("(u{bits})")).filter(|inner| trim_parens(inner) != *inner);
    inner.unwrap_or(value)
}

/// What C knows of a value after it has widened a small one to an `int`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Kind {
    /// Of 64 bits.
    long: bool,
    signed: bool,
    /// It can be below 0.
    negative: bool,
}

impl Kind {
    fn of(ty: &str) -> Option<Self> {
        let (long, signed, negative) = match ty {
            "u8" | "u16" => (false, true, false),
            "i8" | "i16" | "i32" => (false, true, true),
            "u32" => (false, false, false),
            "i64" => (true, true, true),
            "u64" | "usize" => (true, false, false),
            _ => return None,
        };
        Some(Self { long, signed, negative })
    }

    fn number(text: &str) -> Option<Self> {
        let (negative, digits) = text.strip_prefix('-').map_or((false, text), |digits| (true, digits));
        let hex = digits.strip_prefix("0x");
        let value = hex.map_or_else(|| digits.parse().ok(), |hex| u64::from_str_radix(hex, 16).ok())?;
        let (int, unsigned) = (value <= 0x7fff_ffff, value <= 0xffff_ffff);
        // Only a hexadecimal constant can be an `unsigned int`.
        let signed = int || (hex.is_none() || !unsigned) && i64::try_from(value).is_ok();
        Some(Self { long: !(int || unsigned && hex.is_some()), signed, negative: negative && signed })
    }

    const fn with(self, other: Self) -> Self {
        let signed = match (self.long, other.long) {
            (true, false) => self.signed,
            (false, true) => other.signed,
            _ => self.signed && other.signed,
        };
        Self { long: self.long || other.long, signed, negative: signed && (self.negative || other.negative) }
    }
}

/// The types of the variables, by their names.
#[derive(Clone, Debug, Default)]
pub struct Types(HashMap<String, &'static str>);

impl FromIterator<(String, &'static str)> for Types {
    fn from_iter<T: IntoIterator<Item = (String, &'static str)>>(types: T) -> Self {
        Self(types.into_iter().collect())
    }
}

impl Types {
    /// Which operands of a comparison of `bits` bits without a sign need a cast, since C would compare
    /// them with one.
    pub fn signed(&self, left: &str, right: &str, bits: u8) -> (bool, bool) {
        // A constant takes the type of the other side.
        let takes = |text: &str, other: Kind| bits >= 32 && other.negative && Kind::number(text).is_some();
        match (self.kind(left), self.kind(right)) {
            (Some(a), Some(b)) if a.with(b).signed => (a.negative && !takes(left, b), b.negative && !takes(right, a)),
            _ => (false, false),
        }
    }

    /// Which operands of a comparison with a sign need a cast, since C would compare them without one.
    pub fn unsigned(&self, left: &str, right: &str) -> (bool, bool) {
        match (self.kind(left), self.kind(right)) {
            (Some(left), Some(right)) if !left.with(right).signed => (!left.signed, !right.signed),
            _ => (false, false),
        }
    }

    /// `text` as a number of `bits` bits with or without a sign, for an operator that depends on it.
    pub fn as_number(&self, text: &str, signed: bool, bits: u8) -> String {
        let fits = self.kind(text).is_none_or(|kind| if signed { kind.signed } else { !kind.negative });
        if fits { text.to_owned() } else { cast(text, if signed { "i" } else { "u" }, bits) }
    }

    /// The type of `text` in C; none when it is not known.
    fn kind(&self, text: &str) -> Option<Kind> {
        let inner = trim_parens(text);
        if inner.contains(" ? ") || inner.contains('"') {
            return None;
        }
        if terms(inner, &TESTS).len() > 1 {
            return Some(Kind { long: false, signed: true, negative: false });
        }
        let mut parts = terms(inner, &ARITHMETIC).into_iter();
        let (_, first) = parts.next()?;
        let mut kind = if parts.len() == 0 { self.operand(inner)? } else { self.kind(first)? };
        for (operator, part) in parts {
            if operator == " >> " {
                continue;
            }
            if operator == " << " {
                // A byte or a word keeps clear of the sign bit when it moves by less than 15 places.
                kind.negative |= kind.signed && part.parse::<u8>().map_or(true, |places| places > 14);
                continue;
            }
            let constant = Kind::number(part).is_some();
            let part = self.kind(part)?;
            let masked = operator == " & " && !(kind.negative && part.negative);
            // A difference can be below 0, and the product of two words can reach the sign bit.
            let below = operator == " - " || operator == " * " && !constant;
            kind = kind.with(part);
            kind.negative = (kind.negative || below && kind.signed) && !masked;
        }
        Some(kind)
    }

    /// The type of one operand: a number, a variable, a load or a cast.
    fn operand(&self, text: &str) -> Option<Kind> {
        if let Some(kind) = Kind::number(text) {
            return Some(kind);
        }
        if let Some(rest) = text.strip_prefix(['-', '~']) {
            return self.kind(rest).map(|kind| Kind { negative: kind.signed, ..kind });
        }
        if let Some(ty) = self.0.get(text) {
            return Kind::of(ty);
        }
        let open = ["*(", "((", "("].into_iter().find(|open| text.starts_with(open))?;
        let (ty, rest) = text[open.len()..].split_at(text[open.len()..].find([' ', ')'])?);
        // `(u8)x`, `*(u8 *)p` or `((u8 *)p)[i]`.
        let fits = if open == "(" { rest.starts_with(')') } else { rest.starts_with(" *)") };
        Kind::of(ty).filter(|_| fits)
    }
}

#[cfg(test)]
mod tests {
    use super::{Types, cast, compared, fit, is_sum, stored};

    fn types() -> Types {
        let types = [("c", "u8"), ("n", "i32"), ("u", "u32"), ("w", "i64"), ("z", "usize"), ("p", "const u8 *")];
        types.into_iter().map(|(name, ty)| (name.to_owned(), ty)).collect()
    }

    #[test]
    fn a_comparison_without_a_sign_needs_a_cast_where_c_has_an_int() {
        let types = types();
        for (left, right) in [
            ("(c - 48)", "9"),
            ("(*(i8 *)(p + 1) - 48)", "9"),
            ("(((u8 *)p)[z] + c - 1)", "9"),
            ("((c - 48) * 10)", "9"),
            ("n", "9"),
            ("(i8)u", "0x7"),
            ("w", "u"),
            ("-c", "9"),
            ("(n >> 2)", "9"),
            ("(c << 24)", "9"),
            ("(c * c)", "9"),
        ] {
            assert_eq!(types.signed(left, right, 32), (true, false), "{left} {right}");
        }
        for (left, right) in [
            ("c", "9"),
            ("(c + 1)", "9"),
            ("(c << 2)", "9"),
            ("(c * 10)", "9"),
            ("(u - 48)", "9"),
            ("(*(u32 *)(p) - 48)", "9"),
            ("(c - z)", "9"),
            ("(n & 15)", "9"),
            ("n", "0xfffffff5"),
            ("n", "u"),
            ("f(c - 1)", "9"),
            ("(p - 1)", "9"),
            ("(c == 45)", "9"),
            ("(n < 0 ? n : 1)", "9"),
            ("(3 + 4)", "9"),
        ] {
            assert_eq!(types.signed(left, right, 32), (false, false), "{left} {right}");
        }
        assert_eq!(types.signed("3", "n", 32), (false, true));
        assert_eq!(types.signed("n", "4000000000", 32), (true, false));
        assert_eq!(types.signed("(n - 1)", "-3", 32), (true, false));
        assert_eq!(types.signed("(c - 1)", "-3", 8), (true, true));
    }

    #[test]
    fn a_comparison_with_a_sign_needs_a_cast_where_c_has_none() {
        let types = types();
        assert_eq!(types.unsigned("*(u32 *)(p + 8)", "5"), (true, false));
        assert_eq!(types.unsigned("n", "u"), (false, true));
        assert_eq!(types.unsigned("(u - n)", "0"), (true, false));
        for (left, right) in [("n", "5"), ("c", "5"), ("w", "u"), ("f(u)", "5")] {
            assert_eq!(types.unsigned(left, right), (false, false), "{left} {right}");
        }
    }

    #[test]
    fn a_shift_keeps_the_sign_of_the_instruction() {
        let types = types();
        assert_eq!(types.as_number("n", false, 32), "(u32)n");
        assert_eq!(types.as_number("(u - 1)", true, 32), "(i32)(u - 1)");
        assert_eq!(types.as_number("n", true, 32), "n");
        assert_eq!(types.as_number("(c + 1)", false, 32), "(c + 1)");
        assert_eq!(types.as_number("f(n)", false, 32), "f(n)");
    }

    #[test]
    fn an_operand_of_a_comparison_keeps_the_brackets_it_needs() {
        assert_eq!(compared("(a - 48)"), "a - 48");
        for text in ["(a & 0xff)", "(a < 1 ? 2 : 3)", "(a == 1)", "a", "f(a, b)"] {
            assert_eq!(compared(text), text);
        }
    }

    #[test]
    fn a_cast_keeps_the_width_and_a_store_does_not_need_it() {
        assert!(is_sum("(~v_1)") && is_sum("(a << 2)") && !is_sum("-1") && !is_sum("(a & 7)") && !is_sum("\"a - b\""));
        assert_eq!(fit("(v_1 + 224)", 8), "(u8)(v_1 + 224)");
        assert_eq!(fit("(~v_1)", 8), "(u8)(~v_1)");
        assert_eq!(cast("*(u32 *)(p + 8)", "i", 32), "(i32)*(u32 *)(p + 8)");
        assert_eq!(cast("((u8 *)p)[v_1 + 1]", "i", 8), "(i8)((u8 *)p)[v_1 + 1]");
        assert_eq!(stored("(u8)(v_1 + 224)", 8), "(v_1 + 224)");
        assert_eq!(stored("(u8)(v_1 + 224) >> 1", 8), "(u8)(v_1 + 224) >> 1");
        assert_eq!(stored("(u8)v_1", 8), "(u8)v_1");
    }
}
