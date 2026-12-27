/*
 * XRef — sums and products of 64 bits
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! `movsxd rax, esi; movsxd rcx, edi; add rax, rcx` adds 64 bits. C adds two `int`s in 32 bits, whatever the
//! sum goes to, so one of them needs a cast (#542, #543).

use super::{Kind, Types, bits_of, cast, terms};
use crate::brackets::{choice, trim_parens};

/// The operands of an expression, each behind its operator.
fn joined(parts: Vec<(&str, String)>) -> String {
    parts.into_iter().fold(String::new(), |text, (operator, part)| text + operator + &part)
}

impl Types {
    /// How many bits the number in `text` needs at most, without its sign.
    pub fn bound(&self, text: &str) -> u32 {
        let inner = trim_parens(text);
        if inner.contains('"') {
            return 64;
        }
        if let Some((_, one, other)) = choice(inner) {
            return self.bound(one).max(self.bound(other));
        }
        if terms(inner, &super::TESTS).len() > 1 || inner.starts_with('!') {
            return 1;
        }
        let of = |parts: &[(&str, &str)]| parts.iter().map(|(_, part)| self.bound(part)).collect::<Vec<_>>();
        let parts = terms(inner, &[" | ", " ^ "]);
        if parts.len() > 1 {
            return of(&parts).into_iter().max().unwrap_or(64);
        }
        let parts = terms(inner, &[" & "]);
        if parts.len() > 1 {
            return of(&parts).into_iter().min().unwrap_or(64);
        }
        let parts = terms(inner, &[" << ", " >> "]);
        if let [(_, first), (operator, places)] = parts[..] {
            let places = places.parse::<u32>().unwrap_or(if operator == " << " { 64 } else { 0 });
            let first = self.bound(first);
            return if operator == " << " { (first + places).min(64) } else { first.saturating_sub(places) };
        }
        let parts = terms(inner, &[" + ", " - "]);
        if parts.len() > 1 {
            let more = parts.len().next_power_of_two().trailing_zeros();
            return (of(&parts).into_iter().max().unwrap_or(64) + more).min(64);
        }
        let parts = terms(inner, &[" * ", " / ", " % "]);
        if parts.len() > 1 {
            let product = parts[1..].iter().all(|(operator, _)| *operator == " * ");
            let bounds = of(&parts);
            return if product { bounds.iter().sum::<u32>().min(64) } else { bounds[0] };
        }
        if let Some(number) = super::number(inner) {
            return 64 - number.leading_zeros();
        }
        if let Some(rest) = inner.strip_prefix(['-', '~']) {
            // The lowest `int` has no opposite of 32 bits.
            return (self.bound(rest) + u32::from(inner.starts_with('-'))).min(64);
        }
        // One bit of an `i16` is its sign.
        let of_type = |ty: &str| u32::from(bits_of(ty)) - u32::from(ty.starts_with('i'));
        if let Some(declared) = self.0.get(inner) {
            return of_type(declared.ty).min(u32::from(declared.bits));
        }
        Self::accessed(inner).filter(|ty| Kind::of(ty).is_some()).map_or(64, of_type)
    }

    /// Whether C computes `text` in 32 bits although its value can need more: the sum of two `u32`, or a
    /// difference of them, which stays above 0 in C.
    fn is_cut(&self, text: &str) -> bool {
        let Some(kind) = self.kind(text) else { return false };
        let inner = trim_parens(text);
        let bits = terms(inner, &[" | ", " ^ "]);
        if bits.len() > 1 {
            // The upper half of a constant below 0 is set.
            return !kind.long && !kind.signed && bits.iter().any(|(_, part)| self.is_negative(part));
        }
        // A sum with one part below 0 can be below 0 too.
        let below = terms(inner, &[" - "]).len() > 1
            || inner.starts_with(['-', '~'])
            || terms(inner, &[" + "]).iter().any(|(_, part)| self.is_negative(part));
        !kind.long && (self.bound(text) > 31 || below && !kind.signed)
    }

    /// Whether the sum `text` can leave the 32 bits that C computes it in.
    pub fn wraps(&self, text: &str) -> bool {
        let inner = trim_parens(text);
        let down = terms(inner, &[" - "]).len() > 1 || inner.starts_with(['-', '~']);
        super::is_sum(inner) && (down || self.bound(inner) > 32)
    }

    /// `text` as a number of 64 bits.
    fn long(&self, text: &str) -> String {
        cast(text, if self.is_negative(text) { "i" } else { "u" }, 64)
    }

    /// The part `text` of a sum. What stands in brackets has been computed by an instruction before.
    fn product(&self, text: &str) -> String {
        if trim_parens(text) == text { self.computed(text) } else { text.to_owned() }
    }

    /// `text`, which an instruction computes in `bits` bits.
    pub fn computed_in(&self, text: &str, bits: u32) -> String {
        if bits == 64 { self.computed(text) } else { text.to_owned() }
    }

    /// `text`, which an instruction computes in 64 bits, with the casts that make C do the same.
    pub fn computed(&self, text: &str) -> String {
        let inner = trim_parens(text);
        if inner.contains('"') || choice(inner).is_some() || self.kind(inner).is_none() {
            return text.to_owned();
        }
        let whole = |changed: String| if inner == text { changed } else { format!("({changed})") };
        if !self.is_cut(inner) {
            // The products of a long sum are not long themselves.
            let parts = terms(inner, &[" + ", " - "]);
            let long = parts.len() > 1 && self.kind(inner).is_some_and(|kind| kind.long);
            let parts = parts.into_iter().map(|(operator, part)| (operator, self.product(part)));
            return if long { whole(joined(parts.collect())) } else { text.to_owned() };
        }
        let by = [[" | ", " ^ "], [" + ", " - "], [" * ", " << "]];
        let Some(parts) = by.into_iter().map(|by| terms(inner, &by)).find(|parts| parts.len() > 1) else {
            let one = terms(inner, &super::ARITHMETIC).len() == 1;
            let sign = inner.strip_prefix(['-', '~']).filter(|_| one);
            return sign.map_or_else(|| text.to_owned(), |rest| whole(format!("{}{}", &inner[..1], self.long(rest))));
        };
        let mut parts: Vec<(&str, String)> = parts.into_iter().map(|(op, part)| (op, self.product(part))).collect();
        // One long operand makes the sums behind it long; those in front of it are cut before.
        let first = parts.iter().position(|(_, part)| Kind::number(part).is_none()).unwrap_or(0);
        let shifts = parts.iter().any(|(operator, _)| *operator == " << ");
        let at = if shifts { 0 } else { first };
        if at > 1 || parts[..2].iter().all(|(_, part)| self.kind(part).is_some_and(|kind| !kind.long)) {
            parts[at].1 = self.long(&parts[at].1);
        }
        whole(joined(parts))
    }
}

#[cfg(test)]
mod tests {
    use crate::c_types::{Declared, Types};

    fn types() -> Types {
        let types = [
            ("n", "i32", 64),
            ("m", "i32", 64),
            ("u", "u32", 64),
            ("low", "u32", 8),
            ("c", "u8", 64),
            ("h", "i16", 64),
            ("w", "i64", 64),
            ("x", "unk64", 64),
            ("p", "const u8 *", 64),
        ];
        types.into_iter().map(|(name, ty, bits)| (name.to_owned(), Declared { ty, bits })).collect()
    }

    #[test]
    fn a_sum_of_32_bits_can_wrap() {
        let types = types();
        assert!(["(u + u)", "(u - 1)", "-u", "(u * 3)"].into_iter().all(|text| types.wraps(text)));
        assert!(!["(low + 1)", "(c + c)", "u", "(u & 7)", "5"].into_iter().any(|text| types.wraps(text)));
    }

    #[test]
    fn a_sum_of_two_ints_in_64_bits_has_a_long_operand() {
        let types = types();
        for (text, long) in [
            ("(n + m)", "((i64)n + m)"),
            ("n + 5", "(i64)n + 5"),
            ("(5 - n)", "(5 - (i64)n)"),
            ("(u + n)", "((u64)u + n)"),
            ("(u * 0xaaaaaaab)", "((u64)u * 0xaaaaaaab)"),
            ("(u << 2)", "((u64)u << 2)"),
            ("(n * 3 + m * 5)", "((i64)n * 3 + (i64)m * 5)"),
            ("(x + n * 4)", "(x + (i64)n * 4)"),
            ("(low - 5)", "((u64)low - 5)"),
            ("(h + (u & 7))", "((i64)h + (u & 7))"),
            ("(-n)", "(-(i64)n)"),
            ("(-4 - (low + n))", "(-4 - (u64)(low + n))"),
            ("((u + low) + n)", "((u64)(u + low) + n)"),
            ("((u * u) << 11) + x", "((u * u) << 11) + x"),
            ("(~u)", "(~(u64)u)"),
            ("((i32)x + 1)", "((i64)(i32)x + 1)"),
            ("(*(u32 *)(p + 4) + u)", "((u64)*(u32 *)(p + 4) + u)"),
            ("(u | -8)", "((u64)u | -8)"),
            ("((w < 0 ? n : m) + 5)", "((i64)(w < 0 ? n : m) + 5)"),
        ] {
            assert_eq!(types.computed(text), long, "{text}");
        }
        for text in [
            "(c + c)",
            "(h * h)",
            "(low + 5)",
            "(w + n)",
            "(p + n)",
            "(p + n * 4)",
            "(x + h * 4)",
            "(f(n) + n)",
            "n",
            "(u & 7) + 1",
            "(n & 0xff) * 8",
            "(n | -8)",
            "(u & -8)",
            "(~u & 0xff)",
            "!(n < 5)",
        ] {
            assert_eq!(types.computed(text), text);
        }
    }
}
