/*
 * XRef — the type of an expression in C
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! What C makes of the operands of an expression: 32 or 64 bits, with or without a sign.

use super::{ARITHMETIC, TESTS, Types, number, terms};
use crate::brackets::{bare, choice, trim_parens};

/// What C knows of a value after it has widened a small one to an `int`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Kind {
    /// Of 64 bits.
    pub(super) long: bool,
    pub(super) signed: bool,
    /// It can be below 0.
    pub(super) negative: bool,
}

impl Kind {
    pub(super) fn of(ty: &str) -> Option<Self> {
        let (long, signed, negative) = match ty {
            "u8" | "u16" => (false, true, false),
            "i8" | "i16" | "i32" => (false, true, true),
            "u32" | "unk32" => (false, false, false),
            "i64" => (true, true, true),
            "u64" | "unk64" => (true, false, false),
            "usize" => (crate::abi::ptr() == 8, false, false),
            _ => return None,
        };
        Some(Self { long, signed, negative })
    }

    pub(super) fn number(text: &str) -> Option<Self> {
        let (negative, digits) = text.strip_prefix('-').map_or((false, text), |digits| (true, digits));
        let (hex, value) = (digits.strip_prefix("0x"), number(digits)?);
        let (int, unsigned) = (value <= 0x7fff_ffff, value <= 0xffff_ffff);
        // Only a hexadecimal constant can be an `unsigned int`.
        let signed = int || (hex.is_none() || !unsigned) && i64::try_from(value).is_ok();
        Some(Self { long: !(int || unsigned && hex.is_some()), signed, negative: negative && signed })
    }

    pub(super) const fn with(self, other: Self) -> Self {
        let signed = match (self.long, other.long) {
            (true, false) => self.signed,
            (false, true) => other.signed,
            _ => self.signed && other.signed,
        };
        Self { long: self.long || other.long, signed, negative: signed && (self.negative || other.negative) }
    }
}

/// The type that a function of the listings themselves returns.
pub(super) fn of_helper(name: &str) -> Option<&'static str> {
    let counts = ["__builtin_popcount", "__builtin_clz", "__builtin_ctz"];
    match name {
        "__builtin_bswap32" | "__clz" | "__clzll" | "__rbit" | "__rev16" => Some("u32"),
        "__builtin_bswap64" | "__rbitll" | "__rev16ll" => Some("u64"),
        "isnan" => Some("u8"),
        _ if name.ends_with("overflow") || counts.iter().any(|count| name.starts_with(count)) => Some("u8"),
        _ => None,
    }
}

impl Types {
    /// The name of the function when `text` is one call of it.
    pub(super) fn callee(text: &str) -> Option<&str> {
        let (name, _) = text.split_once('(')?;
        let named = name.ends_with(|c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '>'));
        let arguments = &text[name.len()..];
        (named && !name.contains(' ') && trim_parens(arguments).len() + 2 == arguments.len()).then_some(name)
    }

    /// The type of `text` in C; none when it is not known.
    pub(super) fn kind(&self, text: &str) -> Option<Kind> {
        let kind = self.typed(text)?;
        // The product of two words can reach the sign bit, and so can a byte that moves up by 24 places.
        let grows = || {
            let inner = bare(text);
            terms(inner, &[" * ", " << "]).len() > 1 && self.bound(inner) > if kind.long { 63 } else { 31 }
        };
        Some(Kind { negative: kind.negative || kind.signed && grows(), ..kind })
    }

    /// The type of `text`, which says only of its parts whether they can be below 0.
    pub(super) fn typed(&self, text: &str) -> Option<Kind> {
        let inner = bare(text);
        if inner.contains('"') {
            return None;
        }
        if let Some((_, one, other)) = choice(inner) {
            return Some(self.kind(one)?.with(self.kind(other)?));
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
                continue;
            }
            let part = self.kind(part)?;
            let masked = operator == " & " && !(kind.negative && part.negative);
            kind = kind.with(part);
            // A difference can be below 0.
            kind.negative = (kind.negative || operator == " - " && kind.signed) && !masked;
        }
        Some(kind)
    }

    /// The type of one operand: a number, a variable, a load or a cast.
    fn operand(&self, text: &str) -> Option<Kind> {
        if let Some(kind) = Kind::number(text) {
            return Some(kind);
        }
        if text.starts_with('!') {
            return Some(Kind { long: false, signed: true, negative: false });
        }
        if let Some(rest) = text.strip_prefix(['-', '~']) {
            return self.kind(rest).map(|kind| Kind { negative: kind.signed, ..kind });
        }
        if let Some(declared) = self.0.get(text) {
            return Kind::of(declared.ty);
        }
        if let Some(name) = Self::callee(text) {
            let result = self.1.get(name).map(|result| result.ty);
            return Kind::of(result.or_else(|| of_helper(name))?);
        }
        Self::accessed(text).and_then(Kind::of)
    }

    /// The type that `text` names itself: `(u8)x`, `*(u8 *)p` or `((u8 *)p)[i]`.
    pub(super) fn accessed(text: &str) -> Option<&str> {
        let open = ["*(", "((", "("].into_iter().find(|open| text.starts_with(open))?;
        let (ty, rest) = text[open.len()..].split_at(text[open.len()..].find([' ', ')'])?);
        let fits = if open == "(" { rest.starts_with(')') } else { rest.starts_with(" *)") };
        fits.then_some(ty)
    }
}
