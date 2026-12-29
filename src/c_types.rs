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

use crate::brackets::{bare, choice, trim_parens};

mod kind;
mod longer;
mod replaced;
#[cfg(test)]
mod tests;

use kind::Kind;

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
    // Neither does one to the same width with a sign.
    if bits == 64
        && kind == "u"
        && let Some(signed) = inner.strip_prefix("(i64)").filter(|_| is_primary(inner))
    {
        inner = signed;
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

/// How a variable is declared.
#[derive(Clone, Copy, Debug)]
pub struct Declared {
    pub ty: &'static str,
    /// How many low bits its values can set, whatever the type has.
    pub bits: u8,
}

/// The types of the variables, by their names, and how many bits the functions that are called set of their
/// results.
#[derive(Clone, Debug, Default)]
pub struct Types(HashMap<String, Declared>, HashMap<String, Declared>);

impl FromIterator<(String, Declared)> for Types {
    fn from_iter<T: IntoIterator<Item = (String, Declared)>>(types: T) -> Self {
        Self(types.into_iter().collect(), HashMap::new())
    }
}

/// How many bits the type `ty` has; a pointer and an unknown type have those of an address.
fn bits_of(ty: &str) -> u8 {
    let digits = ty.strip_prefix("unk").or_else(|| ty.strip_prefix(['u', 'i'])).and_then(|digits| digits.parse().ok());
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

    /// The variables that hold a number in floating point, with their types.
    pub fn numbers(&self) -> std::collections::HashMap<String, &'static str> {
        let numbers = self.0.iter().filter(|(_, declared)| declared.ty.starts_with('f'));
        numbers.map(|(name, declared)| (name.clone(), declared.ty)).collect()
    }

    /// Adds the variable `name`.
    pub fn declare(&mut self, name: String, ty: &'static str) {
        self.0.insert(name, Declared { ty, bits: bits_of(ty) });
    }

    /// The function `name` returns a value of the type `ty` with no more than `bits` bits.
    pub fn returns(&mut self, name: String, ty: &'static str, bits: u8) {
        self.1.insert(name, Declared { ty, bits });
    }

    /// Whether `text` is a call of a function that sets no more than 32 bits of its result.
    pub fn is_short_call(&self, text: &str) -> bool {
        let result = Self::callee(bare(text)).and_then(|name| self.1.get(name));
        result.is_some_and(|result| matches!(result.ty, "u8" | "u16" | "u32" | "i32"))
    }

    /// Whether `text` is one call of a function whose result has no known type: it can have a sign.
    pub fn is_call(&self, text: &str) -> bool {
        Self::callee(bare(text)).is_some() && self.kind(text).is_none()
    }

    /// The variable `other` has the type of `name`.
    pub fn alias(&mut self, name: &str, other: String) {
        if let Some(&declared) = self.0.get(name) {
            self.0.insert(other, declared);
        }
    }

    /// Adds `copy` as a variable with the type and the values of `name`, or with the type `otherwise` when that
    /// is a pointer or has no known type. Returns the type.
    pub fn copy(&mut self, name: &str, copy: &str, otherwise: &'static str) -> &'static str {
        let same = self.0.get(name).filter(|declared| Kind::of(declared.ty).is_some() || declared.ty == "f32");
        let declared = same.copied().unwrap_or(Declared { ty: otherwise, bits: 64 });
        self.0.insert(copy.to_owned(), declared);
        declared.ty
    }

    /// The variable `name` has values of `bits` bits from here on, whatever its type is.
    pub fn limit(&mut self, name: &str, bits: u8) {
        if let Some(declared) = self.0.get_mut(name) {
            declared.bits = bits;
        }
    }

    /// The type of the variable `name`.
    pub fn declared_type(&self, name: &str) -> Option<&'static str> {
        self.0.get(name).map(|declared| declared.ty)
    }

    /// How many bits the type of the variable `name` has.
    pub fn declared_bits(&self, name: &str) -> Option<u8> {
        self.0.get(name).map(|declared| bits_of(declared.ty))
    }

    /// Whether the value of `text` can have bits above the low `bits` that an instruction reads.
    pub fn is_wide(&self, text: &str, bits: u8) -> bool {
        let inner = bare(text);
        if bits >= 64 || inner.contains('"') {
            return false;
        }
        if let Some((_, one, other)) = choice(inner) {
            let extends = self.extends(inner, bits);
            return [one, other].iter().any(|arm| self.reaches(arm, bits) || extends && self.is_negative(arm));
        }
        if terms(inner, &TESTS).len() > 1 {
            return false;
        }
        // From the operator that binds loosest to the one that binds tightest.
        let parts = terms(inner, &[" | ", " ^ "]);
        if parts.len() > 1 {
            let extends = self.extends(inner, bits);
            // `v | 0xffffffef` has bits above a byte.
            return parts.iter().any(|(_, part)| self.reaches(part, bits) || extends && self.is_negative(part));
        }
        let parts = terms(inner, &[" & "]);
        if parts.len() > 1 {
            let extends = self.kind(inner).is_none() || self.extends(inner, bits);
            let reaches = |part: &str| self.reaches(part, bits) || extends && self.is_negative(part);
            return parts.iter().all(|(_, part)| reaches(part));
        }
        let parts = terms(inner, &[" << ", " >> "]);
        if let Some((_, first)) = parts.first().filter(|_| parts.len() > 1) {
            let up = parts.iter().any(|(operator, _)| *operator == " << ");
            // A byte that moves up by 10 places reaches bit 17 of an `int`.
            let reaches =
                || self.kind(first).is_some_and(|kind| bits < 32 || kind.long) && self.bound(inner) > bits.into();
            return if up { self.is_longer(first, bits) || reaches() } else { self.is_wide(first, bits) };
        }
        // A carry leaves the low bits when C computes the sum in a longer type, at least in an `int`.
        let parts = terms(inner, &[" + ", " - ", " * ", " / ", " % "]);
        if parts.len() > 1 {
            return bits < 32 && self.kind(inner).is_some() || parts.iter().any(|(_, part)| self.is_longer(part, bits));
        }
        if let Some(rest) = inner.strip_prefix(['-', '~']) {
            // C computes at least an `int`, also of a byte.
            return bits < 32 && self.kind(inner).is_some() || self.is_longer(rest, bits);
        }
        if let Some(declared) = self.0.get(inner) {
            return bits_of(declared.ty).min(declared.bits) > bits;
        }
        if let Some(result) = Self::callee(inner).and_then(|name| self.1.get(name)) {
            return result.bits > bits;
        }
        self.is_longer(inner, bits)
    }

    /// Whether a part of `text` that is below 0 has bits of its sign above the low `bits`: those of an `int`,
    /// and next to a longer value more.
    fn extends(&self, text: &str, bits: u8) -> bool {
        bits < 32 || self.kind(text).is_some_and(|kind| kind.long)
    }

    /// Whether C computes `text` in a type of more than `bits` bits, as far as the types are known.
    pub fn is_longer(&self, text: &str, bits: u8) -> bool {
        let inner = bare(text);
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
        if let Some(name) = Self::callee(inner) {
            let ty = self.1.get(name).map(|result| result.ty).or_else(|| kind::of_helper(name));
            if let Some(ty) = ty {
                return bits_of(ty) > bits;
            }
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
        let reaches = |kind: Kind| kind.signed && self.bound(text) > if kind.long { 63 } else { 31 };
        let fits = |kind: Kind| {
            if signed { kind.signed && (bits >= 32 || kind.negative) } else { !kind.negative && !reaches(kind) }
        };
        // The sign of an unknown value is not known either.
        let fits = self.kind(text).map_or_else(|| !signed || number(text).is_some(), fits);
        // The sign of 32 bits is not the one of a longer variable.
        let cut = if signed { self.is_longer(text, bits) } else { self.is_wide(text, bits) };
        if fits && !cut { text.to_owned() } else { cast(text, if signed { "i" } else { "u" }, bits) }
    }

    /// `text`, which an instruction of `bits` bits shifts to the right by `places` with or without its sign. C
    /// cannot shift 32 bits by 32 places and more.
    pub fn moved_down(&self, text: &str, signed: bool, bits: u8, places: &str) -> String {
        let text = self.as_number(text, signed, bits);
        // `mov eax, 0xfffffff5; shr al, 7` shifts 0xf5.
        let above = number(&text).filter(|number| bits < 64 && number >> bits != 0);
        let text = match above {
            Some(_) if signed => cast(&text, "i", bits),
            Some(number) => crate::expr::num(number & ((1 << bits) - 1)),
            None => text,
        };
        let far = places.parse::<u32>().map_or(true, |places| places > 31);
        let short = bits == 64 && far && self.kind(&text).is_some_and(|kind| !kind.long);
        if short { cast(&text, if signed { "i" } else { "u" }, 64) } else { text }
    }

    /// Whether `text` can be below 0 in C.
    pub fn is_negative(&self, text: &str) -> bool {
        self.kind(text).is_some_and(|kind| kind.negative)
    }
}
