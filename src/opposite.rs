/*
 * XRef — the opposite of a condition
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A listing turns a condition around when it takes a `goto` out or moves a test into the head of a loop.
//! The text alone does not always tell the opposite: with a NaN neither `a > b` nor `a <= b` holds. The
//! branch that a condition comes from has both, so the one from there goes first (#533, #534).

use std::collections::HashMap;

use crate::brackets::{is_one, operators, trim_parens};
use crate::cfg::{Block, Term};

/// The comparisons, each next to its opposite.
const COMPARISONS: [(&str, &str); 6] = [("==", "!="), ("!=", "=="), ("<", ">="), (">=", "<"), (">", "<="), ("<=", ">")];

/// The two sides of `text` and the comparison between them, when it is the only one outside of the brackets
/// and nothing there binds looser.
pub fn comparison(text: &str) -> Option<(&str, &str, &str)> {
    let compares = |operator: &str| COMPARISONS.iter().any(|(other, _)| *other == operator);
    let mut found = None;
    for (at, operator) in operators(text) {
        if compares(operator) {
            if found.is_some() {
                return None;
            }
            found = Some((&text[..at], operator, &text[at + operator.len() + 2..]));
        } else if !matches!(operator, "+" | "-" | "*" | "/" | "%" | "<<" | ">>") {
            return None;
        }
    }
    found
}

/// The opposite of `condition` as far as its text tells, for numbers that always have an order.
pub fn invert(condition: &str) -> String {
    let text = trim_parens(condition.trim());
    if let Some(rest) = text.strip_prefix('!').filter(|rest| is_one(rest)) {
        return trim_parens(rest).to_owned();
    }
    if let Some((left, operator, right)) = comparison(text) {
        let opposite = COMPARISONS.iter().find(|(other, _)| *other == operator).map_or("", |(_, opposite)| opposite);
        return format!("{left} {opposite} {right}");
    }
    // `!f(x)` and `!a.b`, but `!(*p)`: what starts with a sign or a cast keeps its brackets.
    let plain = is_one(text) && text.starts_with(|c: char| c.is_alphanumeric() || c == '_');
    if plain { format!("!{text}") } else { format!("!({text})") }
}

/// The opposites of the conditions of a function, by their texts.
#[derive(Debug, Default)]
pub struct Opposites {
    known: HashMap<String, String>,
    /// The function compares numbers that can be a NaN: the opposite of `a > b` is `!(a > b)`.
    unordered: bool,
}

impl Opposites {
    /// Those of the conditions that end `blocks`.
    pub fn of_blocks(blocks: &[Block]) -> Self {
        let mut opposites = Self::default();
        opposites.learn(blocks);
        opposites
    }

    /// Adds the conditions that end `blocks`.
    pub fn learn(&mut self, blocks: &[Block]) {
        for block in blocks {
            if let Term::Cond { cond, neg, .. } = &block.term {
                self.add(cond, neg);
                self.add(neg, cond);
            }
        }
    }

    fn add(&mut self, condition: &str, opposite: &str) {
        let (condition, opposite) = (trim_parens(condition.trim()), trim_parens(opposite.trim()));
        self.unordered |= has_order(condition) && invert(condition) != opposite;
        self.known.entry(condition.to_owned()).or_insert_with(|| opposite.to_owned());
    }

    /// The opposite of `condition`.
    pub fn of(&self, condition: &str) -> String {
        let text = trim_parens(condition.trim());
        if let Some(opposite) = self.known.get(text) {
            return opposite.clone();
        }
        if self.unordered && has_order(text) { format!("!({text})") } else { invert(text) }
    }
}

/// Whether `text` compares two values by their order.
fn has_order(text: &str) -> bool {
    comparison(text).is_some_and(|(_, operator, _)| !matches!(operator, "==" | "!="))
}

#[cfg(test)]
mod tests {
    use super::{Opposites, comparison, invert};
    use crate::cfg::{Block, Term};

    #[test]
    fn only_the_comparison_outside_of_the_brackets_turns_around() {
        for (condition, opposite) in [
            ("a == b", "a != b"),
            ("(a < b)", "a >= b"),
            ("((i64)(-v_1) >= 0 ? v_1 : (-v_1)) > 0x1388", "((i64)(-v_1) >= 0 ? v_1 : (-v_1)) <= 0x1388"),
            ("((a == b) & c) != 0", "((a == b) & c) == 0"),
            ("(a != 1 & b != 2) == 0", "(a != 1 & b != 2) != 0"),
            ("a + 1 << 2 <= b[i == 3]", "a + 1 << 2 > b[i == 3]"),
            (r#"name != "a == b""#, r#"name == "a == b""#),
            ("f(a < b)", "!f(a < b)"),
            ("a", "!a"),
            ("*(u8 *)a", "!(*(u8 *)a)"),
            ("!a", "a"),
            ("!(a)", "a"),
            ("!f(a, b == c)", "f(a, b == c)"),
            ("!(a && b)", "a && b"),
            ("!(a) && !(b)", "!(!(a) && !(b))"),
            ("!a == b", "!a != b"),
            ("a as T", "!(a as T)"),
            ("!f(a) /* b */", "f(a) /* b */"),
            ("a == b == c", "!(a == b == c)"),
            ("a & b == c", "!(a & b == c)"),
            ("a < b && c < d", "!(a < b && c < d)"),
            ("a ? b == c : d", "!(a ? b == c : d)"),
        ] {
            assert_eq!(invert(condition), opposite, "{condition}");
        }
    }

    #[test]
    fn a_comparison_has_two_sides() {
        assert_eq!(comparison("(a > b) - 1 < c"), Some(("(a > b) - 1", "<", "c")));
        assert_eq!(comparison("(a > b)"), None);
        assert_eq!(comparison("a > b ? c : d"), None);
    }

    #[test]
    fn the_branch_knows_the_opposite_of_its_condition() {
        let branch = |cond: &str, neg: &str| Block {
            start: 0,
            stmts: Vec::new(),
            term: Term::Cond { cond: cond.to_owned(), neg: neg.to_owned(), target: 8 },
        };
        let numbers = Opposites::of_blocks(&[branch("(a > b)", "(a <= b || (isnan(a) || isnan(b)))")]);
        assert_eq!(numbers.of("a > b"), "a <= b || (isnan(a) || isnan(b))");
        assert_eq!(numbers.of("a <= b || (isnan(a) || isnan(b))"), "a > b");
        // Another condition of the same function can compare such numbers too.
        assert_eq!(numbers.of("c < d"), "!(c < d)");
        assert_eq!(numbers.of("c == d"), "c != d");
        assert_eq!(Opposites::of_blocks(&[branch("n > 5", "n <= 5")]).of("c < d"), "c >= d");
    }
}
