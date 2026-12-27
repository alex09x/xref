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

use crate::brackets::{choice, trim_parens};

mod longer;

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
    // One cast to a width is enough, and one to a longer type changes nothing.
    let mut inner = trim_parens(text);
    for longer in [64, 32, 16, 8].into_iter().filter(|&longer| longer >= usize::from(bits)) {
        inner = trim_parens(stored(inner, longer));
    }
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
    let inner = value.strip_prefix(&format!("(u{bits})"));
    inner.filter(|inner| trim_parens(inner) != *inner || is_primary(inner)).unwrap_or(value)
}

/// The value of a constant without a sign.
fn number(text: &str) -> Option<u64> {
    text.strip_prefix("0x").map_or_else(|| text.parse().ok(), |hex| u64::from_str_radix(hex, 16).ok())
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
            "u32" | "unk32" => (false, false, false),
            "i64" => (true, true, true),
            "u64" | "usize" | "unk64" => (true, false, false),
            _ => return None,
        };
        Some(Self { long, signed, negative })
    }

    fn number(text: &str) -> Option<Self> {
        let (negative, digits) = text.strip_prefix('-').map_or((false, text), |digits| (true, digits));
        let (hex, value) = (digits.strip_prefix("0x"), number(digits)?);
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

/// How a variable is declared.
#[derive(Clone, Copy, Debug)]
pub struct Declared {
    pub ty: &'static str,
    /// How many low bits its values can set, whatever the type has.
    pub bits: u8,
}

/// The types of the variables, by their names.
#[derive(Clone, Debug, Default)]
pub struct Types(HashMap<String, Declared>);

impl FromIterator<(String, Declared)> for Types {
    fn from_iter<T: IntoIterator<Item = (String, Declared)>>(types: T) -> Self {
        Self(types.into_iter().collect())
    }
}

/// How many bits the type `ty` has; a pointer and an unknown type have those of an address.
fn bits_of(ty: &str) -> u8 {
    let digits = ty.strip_prefix(['u', 'i']).and_then(|digits| digits.parse().ok());
    digits.unwrap_or_else(|| if crate::abi::ptr() == 4 { 32 } else { 64 })
}

impl Types {
    /// The variables that `lines` declare: `u32 v_1;` and `i64 arg_0`.
    pub fn declarations<'a>(lines: impl Iterator<Item = &'a str>) -> Self {
        let known = ["u8", "i8", "u16", "i16", "u32", "i32", "u64", "i64"];
        let declared = |line: &'a str| {
            let (ty, name) = line.trim().trim_end_matches(';').split_once(' ')?;
            let ty = known.into_iter().find(|known| *known == ty)?;
            let named = !name.is_empty() && name.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'_');
            named.then(|| (name.to_owned(), Declared { ty, bits: 64 }))
        };
        lines.filter_map(declared).collect()
    }

    /// Adds the variable `name`.
    pub fn declare(&mut self, name: String, ty: &'static str) {
        self.0.insert(name, Declared { ty, bits: bits_of(ty) });
    }

    /// The variable `name` has values of `bits` bits from here on, whatever its type is.
    pub fn limit(&mut self, name: &str, bits: u8) {
        if let Some(declared) = self.0.get_mut(name) {
            declared.bits = bits;
        }
    }

    /// How many bits the type of the variable `name` has.
    pub fn declared_bits(&self, name: &str) -> Option<u8> {
        self.0.get(name).map(|declared| bits_of(declared.ty))
    }

    /// Whether the value of `text` can have bits above the low `bits` that an instruction reads.
    pub fn is_wide(&self, text: &str, bits: u8) -> bool {
        let inner = trim_parens(text);
        if bits >= 64 || inner.contains('"') {
            return false;
        }
        if let Some((_, one, other)) = choice(inner) {
            return self.is_wide(one, bits) || self.is_wide(other, bits);
        }
        if terms(inner, &TESTS).len() > 1 {
            return false;
        }
        // From the operator that binds loosest to the one that binds tightest.
        let parts = terms(inner, &[" | ", " ^ "]);
        if parts.len() > 1 {
            return parts.iter().any(|(_, part)| self.is_wide(part, bits));
        }
        let parts = terms(inner, &[" & "]);
        if parts.len() > 1 {
            // An `int` below 0 is longer than it looks next to a long value.
            let long = self.kind(inner).is_none_or(|kind| kind.long);
            let reaches = |part: &str| self.reaches(part, bits) || long && self.is_negative(part);
            return parts.iter().all(|(_, part)| reaches(part));
        }
        let parts = terms(inner, &[" << ", " >> "]);
        if let Some((_, first)) = parts.first().filter(|_| parts.len() > 1) {
            let up = parts.iter().any(|(operator, _)| *operator == " << ");
            return if up { self.is_longer(first, bits) } else { self.is_wide(first, bits) };
        }
        // A carry leaves the low bits when C computes the sum in a longer type, at least in an `int`.
        let parts = terms(inner, &[" + ", " - ", " * ", " / ", " % "]);
        if parts.len() > 1 {
            return bits < 32 && self.kind(inner).is_some() || parts.iter().any(|(_, part)| self.is_longer(part, bits));
        }
        if let Some(rest) = inner.strip_prefix(['-', '~']) {
            return self.is_longer(rest, bits);
        }
        if let Some(declared) = self.0.get(inner) {
            return bits_of(declared.ty).min(declared.bits) > bits;
        }
        self.is_longer(inner, bits)
    }

    /// Whether C computes `text` in a type of more than `bits` bits, as far as the types are known.
    pub fn is_longer(&self, text: &str, bits: u8) -> bool {
        let inner = trim_parens(text);
        if bits >= 64 || inner.contains('"') {
            return false;
        }
        if let Some((_, one, other)) = choice(inner) {
            return self.is_longer(one, bits) || self.is_longer(other, bits);
        }
        if terms(inner, &TESTS).len() > 1 {
            return false;
        }
        let parts = terms(inner, &ARITHMETIC);
        if parts.len() > 1 {
            let mut counted = parts.iter().filter(|(operator, _)| !matches!(*operator, " << " | " >> "));
            return counted.any(|(_, part)| self.is_longer(part, bits));
        }
        if let Some(number) = Kind::number(inner) {
            return bits == 32 && number.long;
        }
        if let Some(rest) = inner.strip_prefix(['-', '~']) {
            return self.is_longer(rest, bits);
        }
        if let Some(declared) = self.0.get(inner) {
            return bits_of(declared.ty) > bits;
        }
        Self::accessed(inner).is_some_and(|ty| Kind::of(ty).is_some() && bits_of(ty) > bits)
    }

    /// Whether the part `text` of an `&` has bits above the low `bits`.
    fn reaches(&self, text: &str, bits: u8) -> bool {
        number(text).map_or_else(|| self.is_wide(text, bits), |mask| mask >> bits != 0)
    }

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

    /// `text` as a number of `bits` bits with or without a sign, for an operator that depends on both.
    pub fn as_number(&self, text: &str, signed: bool, bits: u8) -> String {
        // An unsigned byte has its sign bit in the middle of an `int`.
        // A product of two words reaches the sign bit of an `int`.
        let reaches = |kind: Kind| kind.signed && !kind.long && self.bound(text) > 31;
        let fits = |kind: Kind| {
            if signed { kind.signed && (bits >= 32 || kind.negative) } else { !kind.negative && !reaches(kind) }
        };
        // The sign of an unknown value is not known either.
        let fits = self.kind(text).map_or_else(|| !signed || number(text).is_some(), fits);
        // The sign of 32 bits is not the one of a longer variable.
        let cut = if signed { self.is_longer(text, bits) } else { self.is_wide(text, bits) };
        if fits && !cut { text.to_owned() } else { cast(text, if signed { "i" } else { "u" }, bits) }
    }

    /// Whether `text` can be below 0 in C.
    pub fn is_negative(&self, text: &str) -> bool {
        self.kind(text).is_some_and(|kind| kind.negative)
    }

    /// The type of `text` in C; none when it is not known.
    fn kind(&self, text: &str) -> Option<Kind> {
        let inner = trim_parens(text);
        if inner.contains('"') {
            return None;
        }
        if let Some((_, one, other)) = choice(inner) {
            return Some(self.kind(one)?.with(self.kind(other)?));
        }
        if terms(inner, &TESTS).len() > 1 || inner.starts_with('!') {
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
        if let Some(declared) = self.0.get(text) {
            return Kind::of(declared.ty);
        }
        Self::accessed(text).and_then(Kind::of)
    }

    /// The type that `text` names itself: `(u8)x`, `*(u8 *)p` or `((u8 *)p)[i]`.
    fn accessed(text: &str) -> Option<&str> {
        let open = ["*(", "((", "("].into_iter().find(|open| text.starts_with(open))?;
        let (ty, rest) = text[open.len()..].split_at(text[open.len()..].find([' ', ')'])?);
        let fits = if open == "(" { rest.starts_with(')') } else { rest.starts_with(" *)") };
        fits.then_some(ty)
    }
}

#[cfg(test)]
mod tests {
    use super::{Declared, Types, cast, compared, fit, is_sum, stored};

    fn types() -> Types {
        let types = [("c", "u8"), ("n", "i32"), ("u", "u32"), ("w", "i64"), ("z", "usize"), ("p", "const u8 *")];
        types.into_iter().map(|(name, ty)| (name.to_owned(), Declared { ty, bits: 64 })).collect()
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
            ("(n < 0 ? n : 1)", "9"),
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
            ("(n < 0 ? c : 1)", "9"),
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
    fn a_part_of_a_variable_needs_a_cast_when_the_rest_can_be_set() {
        let declared =
            [("x", "u64", 64), ("low", "u64", 32), ("byte", "unk64", 8), ("u", "u32", 64), ("p", "const u8 *", 64)];
        let types: Types =
            declared.into_iter().map(|(name, ty, bits)| (name.to_owned(), Declared { ty, bits })).collect();
        for (text, bits) in [
            ("x", 32),
            ("x", 8),
            ("low", 16),
            ("u", 8),
            ("(x - 48)", 32),
            ("*(u32 *)(p)", 8),
            ("(x & u)", 16),
            ("~x", 32),
            ("~low", 32),
            ("(low + 1)", 32),
            ("(low << 1)", 32),
            ("(u + 0x100000000)", 32),
            ("(u + 1)", 8),
            ("(x & 255 | x)", 32),
            ("(x & -3)", 32),
            ("((i32)u & x)", 32),
        ] {
            assert!(types.is_wide(text, bits), "{text} {bits}");
        }
        for (text, bits) in [
            ("low", 32),
            ("byte", 8),
            ("u", 32),
            ("(low >> 3)", 32),
            ("(low | byte)", 32),
            ("(u + 1)", 32),
            ("(x & 255 | u)", 32),
            ("*(u8 *)(p)", 8),
            ("(x & 15)", 8),
            ("(x == 1)", 8),
            ("f(x)", 32),
            ("5", 8),
            ("x", 64),
        ] {
            assert!(!types.is_wide(text, bits), "{text} {bits}");
        }
        assert_eq!(types.as_number("x", false, 32), "(u32)x");
        assert_eq!(types.as_number("low", false, 32), "low");
        assert_eq!(types.as_number("low", true, 32), "(i32)low");
        assert_eq!(types.as_number("*(u8 *)(p)", true, 8), "(i8)*(u8 *)(p)");
        assert_eq!(types.as_number("*(i8 *)(p)", true, 8), "*(i8 *)(p)");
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
        assert_eq!(stored("(u8)v_1", 8), "v_1");
        assert_eq!(cast("(u32)v_1", "i", 32), "(i32)v_1");
    }
}
