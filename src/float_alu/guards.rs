/*
 * XRef — NaN tests a float condition does not need (#281)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A compiler tests parity (`jp`) before a float branch, and the two branches merge into
//! `!(isnan(a) || isnan(b)) && (a > b)`. C's `<`, `<=`, `>`, `>=` and `==` are already false when
//! either side is a NaN, so the NaN test adds nothing: the condition is `(a > b)`.

use std::ops::Range;

/// The ordered comparisons: false on a NaN in C.
const ORDERED: [&str; 5] = [">", ">=", "<", "<=", "=="];

/// `text` with every NaN test an ordered comparison of the same operands makes redundant removed.
pub fn simplify(text: &str) -> String {
    // Each pass makes every NaN test it can simpler at once; each edit shortens the text, so this
    // ends. Nested tests take another pass.
    let mut text = text.to_owned();
    let mut changed = false;
    loop {
        let edits = edits(&text);
        if edits.is_empty() {
            if !changed {
                return text;
            }
            // Each round removes one pair: repeat until none is left.
            loop {
                let unwrapped = unwrap_doubled(&text);
                if unwrapped == text {
                    return text;
                }
                text = unwrapped;
            }
        }
        changed = true;
        let mut out = String::with_capacity(text.len());
        let mut copied = 0;
        for (range, with) in edits {
            out.push_str(&text[copied..range.start]);
            out.push_str(&with);
            copied = range.end;
        }
        out.push_str(&text[copied..]);
        text = out;
    }
}

/// `if ((a > b)) {` as `if (a > b) {`: a simplified condition can leave a group that fills the
/// parentheses of an `if` or `while` whole.
fn unwrap_doubled(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let (mut copied, mut from) = (0, 0);
    while let Some((at, len)) = ["if ((", "while (("]
        .iter()
        .filter_map(|keyword| Some((from + text[from..].find(keyword)?, keyword.len())))
        .min()
    {
        from = at + len;
        // A statement keyword, not the end of a longer name (`elif`, `do_while`).
        if !(at == 0 || text[..at].ends_with(char::is_whitespace)) {
            continue;
        }
        // The inner group must close right before the keyword's own `)`.
        let inner = at + len - 1;
        let Some(length) = balanced(&text[inner + 1..]) else { continue };
        let close = inner + 1 + length;
        if text[close + 1..].starts_with(')') {
            out.push_str(&text[copied..inner]);
            out.push_str(&text[inner + 1..close]);
            copied = close + 1;
            from = close + 1;
        }
    }
    out.push_str(&text[copied..]);
    out
}

/// The negation of `<` and `<=` that is true on a NaN, as `(a < b || nan)` is.
const NEGATED: [(&str, &str); 2] = [("<", ">="), ("<=", ">")];

type Edit = (Range<usize>, String);

/// Every redundant NaN test of `text` that does not overlap an earlier one, in order.
fn edits(text: &str) -> Vec<Edit> {
    let mut found: Vec<Edit> = Vec::new();
    let mut from = 0;
    while let Some(offset) = text[from..].find("(isnan(") {
        let start = from + offset;
        from = start + 1;
        if let Some((range, with)) = edit_at(text, start)
            && found.last().is_none_or(|(last, _)| last.end <= range.start)
        {
            from = from.max(range.end);
            found.push((range, with));
        }
    }
    found
}

/// What the NaN test starting at `start` simplifies to, when it is redundant.
fn edit_at(text: &str, start: usize) -> Option<Edit> {
    let (left, right) = operands(&text[start..])?;
    let nan = format!("(isnan({left}) || isnan({right}))");
    if !text[..start].ends_with('!') {
        return unordered_or(text, start, left, right, &nan);
    }
    let at = start - 1;
    let end = at + 1 + nan.len();
    for op in ORDERED {
        let compare = format!("({left} {op} {right})");
        // `!nan && (a op b)` and `!nan && (a op b || nan)`, starting here.
        for after in [compare.clone(), format!("({left} {op} {right} || {nan})")] {
            if text[end..].starts_with(" && ") && text[end + 4..].starts_with(after.as_str()) {
                return Some((at..end + 4 + after.len(), compare));
            }
        }
        // `(a op b) && !nan`, ending here.
        let before = format!("{compare} && ");
        if text[..at].ends_with(before.as_str()) {
            return Some((at - before.len()..end, compare));
        }
    }
    None
}

/// A NaN test at `start` that a disjunction makes redundant: `(a <= b || nan)` is `!(a > b)`, and
/// `nan || !(a > b)` or `!(a > b) || nan` is `!(a > b)`, a negated ordered comparison being true on
/// a NaN.
fn unordered_or(text: &str, start: usize, left: &str, right: &str, nan: &str) -> Option<Edit> {
    let end = start + nan.len();
    for (op, negated) in NEGATED {
        let before = format!("({left} {op} {right} || ");
        if text[..start].ends_with(before.as_str()) && text[end..].starts_with(')') {
            // The group keeps its parentheses: they may be those of an `if`.
            return Some((start - before.len()..end + 1, format!("(!({left} {negated} {right}))")));
        }
    }
    // An `&&` next to the disjunction would bind one side tighter: only a whole `||` chain member.
    let opens = |at: usize| text[..at].ends_with('(') || text[..at].ends_with("|| ");
    let closes =
        |at: usize| text[at..].starts_with(')') || text[at..].starts_with(" ||") || text[at..].starts_with(';');
    for op in ORDERED {
        // `!(a op b)`, bare or in the parentheses a rewritten disjunction keeps.
        for negation in [format!("!({left} {op} {right})"), format!("(!({left} {op} {right}))")] {
            let after = format!(" || {negation}");
            if opens(start) && text[end..].starts_with(after.as_str()) && closes(end + after.len()) {
                return Some((start..end + after.len(), negation));
            }
            let before = format!("{negation} || ");
            if text[..start].ends_with(before.as_str()) && opens(start - before.len()) && closes(end) {
                return Some((start - before.len()..end, negation));
            }
        }
    }
    None
}

/// `a` and `b` of `(isnan(a) || isnan(b))` at the start of `text`, with balanced parentheses.
fn operands(text: &str) -> Option<(&str, &str)> {
    let rest = text.strip_prefix("(isnan(")?;
    let left = balanced(rest)?;
    let rest = rest[left..].strip_prefix(") || isnan(")?;
    let right = balanced(rest)?;
    rest[right..].starts_with("))").then(|| (&text[7..7 + left], &rest[..right]))
}

/// The length of `text` up to the `)` that closes the expression it starts.
fn balanced(text: &str) -> Option<usize> {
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

#[cfg(test)]
mod tests {
    use super::simplify;

    #[test]
    fn ordered_comparisons_drop_their_nan_tests() {
        let guarded = "if (!(isnan(a) || isnan(f(b))) && (a > f(b))) {";
        assert_eq!(simplify(guarded), "if (a > f(b)) {");
        let below = "x = !(isnan(a) || isnan(b)) && (a <= b || (isnan(a) || isnan(b)));";
        assert_eq!(simplify(below), "x = (a <= b);");
        assert_eq!(simplify("y = (a >= b) && !(isnan(a) || isnan(b));"), "y = (a >= b);");
        // `!=` is true on a NaN in C: its test stays, and so does one about other operands.
        let kept = "z = !(isnan(a) || isnan(b)) && (a != b) || !(isnan(c) || isnan(d)) && (a > b);";
        assert_eq!(simplify(kept), kept);
    }

    #[test]
    fn a_comparison_or_its_nan_test_reads_as_a_negation() {
        assert_eq!(simplify("v = (a <= b || (isnan(a) || isnan(b)));"), "v = (!(a > b));");
        // The parentheses may be those of an `if`: they stay.
        assert_eq!(simplify("if (a < b || (isnan(a) || isnan(b))) {"), "if (!(a >= b)) {");
        let doubled = "if (((isnan(a) || isnan(b)) || (a <= b || (isnan(a) || isnan(b))))) {";
        assert_eq!(simplify(doubled), "if (!(a > b)) {");
        // A group that does not fill the condition keeps its parentheses.
        assert_eq!(simplify("if (!(isnan(a) || isnan(b)) && (a > b) && c) {"), "if ((a > b) && c) {");
        // Next to `&&` the disjunction is not one chain: left alone.
        let mixed = "w = (isnan(a) || isnan(b)) || !(a > b) && x;";
        assert_eq!(simplify(mixed), mixed);
        // A plain unordered test is what `jp` alone means.
        assert_eq!(simplify("if (isnan(a) || isnan(b)) {"), "if (isnan(a) || isnan(b)) {");
    }
}
