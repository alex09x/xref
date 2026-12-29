/*
 * XRef — tests of a comparison that is in a register
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! `cmpltpd xmm1, xmm0; movd eax, xmm1; test al, 1; je` tests a comparison: `((a < b) & 1) == 0` is `!(a < b)`
//! (#567).

use crate::brackets::{bare, is_one, operators};

/// Whether `text` is 0 or 1: a comparison, or several of them.
fn is_truth(text: &str) -> bool {
    let text = bare(text);
    let mut found = operators(text).peekable();
    if found.peek().is_none() {
        return text.strip_prefix('!').is_some_and(|rest| is_one(rest) && rest.starts_with(['(', 'i']));
    }
    found.all(|(_, operator)| matches!(operator, "&&" | "||" | "<" | "<=" | ">" | ">=" | "==" | "!="))
}

/// Where the bracket opens that `text` ends in.
fn opening(text: &str) -> Option<usize> {
    let mut depth = 0_usize;
    for (index, byte) in text.bytes().enumerate().rev() {
        match byte {
            b')' => depth += 1,
            b'(' if depth == 0 => return Some(index),
            b'(' => depth -= 1,
            _ => {}
        }
    }
    None
}

/// Whether `test` asks a number that the listing names, `isnan(0.5)`: it is none.
fn asks_constant(test: &str) -> bool {
    test.strip_prefix("isnan(").and_then(|text| text.strip_suffix(')')).is_some_and(is_constant)
}

/// Whether `text` is a number such as `-1.25f`.
pub fn is_constant(text: &str) -> bool {
    let number = text.strip_prefix('-').unwrap_or(text);
    number.starts_with(|first: char| first.is_ascii_digit())
        && number.trim_end_matches(['f', 'L']).parse::<f64>().is_ok()
}

/// `(isnan(a) || isnan(a))`, as `ucomisd xmm0, xmm0; jp` prints, is `isnan(a)`, and so is
/// `(isnan(a) || isnan(0.5))`.
fn one_nan(text: &str) -> String {
    const NAN: &str = "isnan(";
    const OR: &str = " || ";
    let mut out = String::with_capacity(text.len());
    let mut left = text;
    while let Some(at) = left.find("(isnan(") {
        let from = &left[at + 1..];
        // One test up to its bracket, and the text behind it.
        let end = |call: &str| {
            let length = opening_end(call.strip_prefix(NAN)?)?;
            Some(NAN.len() + length + 1)
        };
        let both = end(from).and_then(|first| {
            let behind = from[first..].strip_prefix(OR)?;
            let second = end(behind).filter(|&second| behind[second..].starts_with(')'))?;
            let (one, other) = (&from[..first], &behind[..second]);
            let kept = if one == other || asks_constant(other) { Some(one) } else { None };
            let kept = kept.or_else(|| asks_constant(one).then_some(other))?;
            Some((kept, first + OR.len() + second + 1))
        });
        let Some((kept, length)) = both else {
            out.push_str(&left[..=at]);
            left = from;
            continue;
        };
        out.push_str(&left[..at]);
        // The brackets of an `if` stay.
        let bare = out.ends_with(['!', '(']) || OPERATORS.iter().any(|operator| out.ends_with(operator));
        let (open, close) = if bare { ("", "") } else { ("(", ")") };
        out.extend([open, kept, close]);
        left = &from[length..];
    }
    out.push_str(left);
    out
}

const OPERATORS: [&str; 4] = ["&& ", "|| ", "return ", " = "];

/// The length of `text` up to the bracket that closes what stands before it.
fn opening_end(text: &str) -> Option<usize> {
    let mut depth = 0_usize;
    for (index, byte) in text.bytes().enumerate() {
        match byte {
            b'(' => depth += 1,
            b')' if depth == 0 => return Some(index),
            b')' => depth -= 1,
            _ => {}
        }
    }
    None
}

/// `text` with the lowest bit of every comparison as the comparison itself, and each test for a NaN once.
pub fn simplify(text: &str) -> String {
    const BIT: &str = " & 1)";
    let mut out = one_nan(text);
    let mut from = 0;
    while let Some(at) = out[from..].find(BIT).map(|at| from + at) {
        from = at + 1;
        let line = out[..at].rfind('\n').map_or(0, |end| end + 1);
        let Some(open) = opening(&out[line..at]).map(|open| line + open) else { continue };
        let truth = out[open + 1..at].to_owned();
        if !is_one(&truth) || !is_truth(&truth) {
            continue;
        }
        let end = at + BIT.len();
        let (end, with) = match &out[end..] {
            rest if rest.starts_with(" == 0)") => (end + 5, format!("!{truth}")),
            rest if rest.starts_with(" != 0)") => (end + 5, truth),
            _ => (end, truth),
        };
        out.replace_range(open..end, &with);
        from = open;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::simplify;

    #[test]
    fn a_number_is_tested_for_a_nan_once() {
        assert_eq!(simplify("return (!(isnan(f(a)) || isnan(f(a))) ? a : b);"), "return (!isnan(f(a)) ? a : b);");
        assert_eq!(simplify("if (isnan(a) || isnan(a)) {"), "if (isnan(a)) {");
        assert_eq!(simplify("x = ((isnan(a) || isnan(a)) || c);"), "x = (isnan(a) || c);");
        assert_eq!(simplify("if (isnan(a) || isnan(0.5)) break;"), "if (isnan(a)) break;");
        assert_eq!(simplify("x = !(isnan(-2.0f) || isnan(b)) && c;"), "x = !isnan(b) && c;");
        assert_eq!(simplify("if (isnan(a) || isnan(1e30L)) break;"), "if (isnan(a)) break;");
        let two = "if (isnan(a) || isnan(b)) {";
        assert_eq!(simplify(two), two);
    }

    #[test]
    fn the_lowest_bit_of_a_comparison_is_the_comparison() {
        assert_eq!(simplify("return (((a < b) && (c < d)) & 1);"), "return ((a < b) && (c < d));");
        assert_eq!(simplify("  if (((a < b) & 1) == 0) {"), "  if (!(a < b)) {");
        assert_eq!(simplify("  if ((!(a < b) & 1) != 0) {"), "  if (!(a < b)) {");
        for kept in ["if ((v_1 & 1) == 0) {", "x = ((a + b) & 1);", "x = (((a < b) + c) & 1);"] {
            assert_eq!(simplify(kept), kept);
        }
    }
}
