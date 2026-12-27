/*
 * XRef — what stands inside and outside of the brackets of an expression
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Expressions are text in a listing. A change to one has to know which operator joins its parts: the one
//! outside of every bracket, literal and comment (#533).

/// Where the literal or the comment that starts at `at` ends, if one does.
fn skipped(bytes: &[u8], at: usize) -> Option<usize> {
    let rest = &bytes[at..];
    match rest {
        [b'"', ..] => {
            let mut end = 1;
            while end < rest.len() && rest[end] != b'"' {
                end += if rest[end] == b'\\' { 2 } else { 1 };
            }
            Some(at + end + 1)
        }
        // A character: no other text has an apostrophe two places further.
        [b'\'', b'\\', _, b'\'', ..] => Some(at + 4),
        [b'\'', _, b'\'', ..] => Some(at + 3),
        [b'/', b'*', ..] => {
            let end = rest.windows(2).skip(2).position(|pair| pair == b"*/");
            Some(at + end.map_or(rest.len(), |end| end + 4))
        }
        _ => None,
    }
}

/// The bytes of `text` outside of its literals and comments: the place of each, the byte, and how many
/// brackets are open behind it.
fn code(text: &str) -> impl Iterator<Item = (usize, u8, i32)> {
    let bytes = text.as_bytes();
    let (mut at, mut depth) = (0, 0);
    std::iter::from_fn(move || {
        while let Some(end) = bytes.get(at).and_then(|_| skipped(bytes, at)) {
            at = end;
        }
        let byte = *bytes.get(at)?;
        depth += i32::from(matches!(byte, b'(' | b'[' | b'{')) - i32::from(matches!(byte, b')' | b']' | b'}'));
        at += 1;
        Some((at - 1, byte, depth))
    })
}

/// `text` without the brackets around all of it.
pub fn trim_parens(text: &str) -> &str {
    if text.len() < 2 || !text.starts_with('(') || !text.ends_with(')') {
        return text;
    }
    let closed = code(text).find(|&(_, _, depth)| depth == 0).map(|(at, ..)| at);
    if closed == Some(text.len() - 1) { &text[1..text.len() - 1] } else { text }
}

/// `text` without any of the brackets around all of it: `((a))` is `a`.
pub fn bare(text: &str) -> &str {
    let mut inner = trim_parens(text);
    while trim_parens(inner).len() < inner.len() {
        inner = trim_parens(inner);
    }
    inner
}

/// The operators outside of every bracket in `text`, with a space on both sides, and where each stands.
pub fn operators(text: &str) -> impl Iterator<Item = (usize, &str)> {
    code(text).filter(|&(_, byte, depth)| byte == b' ' && depth == 0).filter_map(|(at, ..)| {
        let word = text[at + 1..].split(' ').next()?;
        let operator = !word.is_empty() && word.bytes().all(|byte| b"=!<>&|^?:+-*/%".contains(&byte));
        // What a comment or the last word leaves behind is no operator.
        (operator && !word.starts_with("/*") && at > 0 && text.len() > at + word.len() + 2).then_some((at, word))
    })
}

/// The condition and the two values of `text` when it is a choice: `a < b ? c : d`.
pub fn choice(text: &str) -> Option<(&str, &str, &str)> {
    let mut found = operators(text).filter(|(_, operator)| matches!(*operator, "?" | ":"));
    let ((ask, "?"), (other, ":")) = (found.next()?, found.next()?) else { return None };
    found.next().is_none().then(|| (&text[..ask], &text[ask + 3..other], &text[other + 3..]))
}

/// `text`, one operand, with the other sign: two minus signs side by side are another operator in C.
pub fn negate(text: &str) -> String {
    match text.strip_prefix('-') {
        Some(rest) if rest.starts_with(|c: char| c.is_ascii_digit()) && is_one(rest) => rest.to_owned(),
        Some(_) => format!("-({text})"),
        None => format!("-{text}"),
    }
}

/// Whether `text` is one operand, without a space outside of its brackets but the one before a comment.
pub fn is_one(text: &str) -> bool {
    let parted = |(at, byte, depth): (usize, u8, i32)| byte == b' ' && depth == 0 && !text[at..].starts_with(" /*");
    !text.is_empty() && !code(text).any(parted)
}

#[cfg(test)]
mod tests {
    use super::{bare, choice, is_one, negate, operators, trim_parens};

    #[test]
    fn brackets_around_all_of_an_expression_go() {
        for (text, inner) in [
            ("(a)", "a"),
            ("((a) + (b))", "(a) + (b)"),
            ("(a) + (b)", "(a) + (b)"),
            ("()", ""),
            ("(a", "(a"),
            ("(a))", "(a))"),
            (r#"(a == "(")"#, r#"a == "(""#),
            (r#"(a == "(") || (b == ")")"#, r#"(a == "(") || (b == ")")"#),
            (r"(c == '(' && d == ')')", r"c == '(' && d == ')'"),
            (r"(c == '\'' && f(d))", r"c == '\'' && f(d)"),
            (r#"("a\")" == b)"#, r#""a\")" == b"#),
            ("(f(x) /* :) */)", "f(x) /* :) */"),
        ] {
            assert_eq!(trim_parens(text), inner, "{text}");
        }
        assert_eq!((trim_parens("((a + b))"), bare("((a + b))"), bare("(a) + (b)")), ("(a + b)", "a + b", "(a) + (b)"));
    }

    #[test]
    fn an_operand_has_no_space_outside_of_its_brackets() {
        assert!(["a", "f(a, b)", "*(u8 *)(a + 1)", "\"a b\"", "f(a) /* b c */"].into_iter().all(is_one));
        assert!(!["", "a as T", "a + b", "(u8 *)a b"].into_iter().any(is_one));
    }

    #[test]
    fn two_minus_signs_do_not_meet() {
        let negated = ["x", "-2", "-0x2", "-x", "(-x)"].map(negate);
        assert_eq!(negated, ["-x", "2", "0x2", "-(-x)", "-(-x)"]);
    }

    #[test]
    fn a_choice_has_three_parts() {
        assert_eq!(choice("a < b ? (c ? 1 : 2) : d"), Some(("a < b", "(c ? 1 : 2)", "d")));
        assert_eq!((choice("(a ? b : c)"), choice("a + b"), choice("a ? b : c ? d : e")), (None, None, None));
    }

    #[test]
    fn only_the_operators_outside_of_the_brackets_count() {
        for (text, found) in [
            ("a == b", vec!["=="]),
            ("(a < 0 ? b : c) > 5", vec![">"]),
            ("f(a == b, c)[d - 1]", vec![]),
            (r#"name != "a == b""#, vec!["!="]),
            ("a & 1 | *(u8 *)(b) << 2", vec!["&", "|", "<<"]),
            ("-a - -b", vec!["-"]),
            ("f() /* a == b */ != 0", vec!["!="]),
            ("a ? b : c", vec!["?", ":"]),
        ] {
            assert_eq!(operators(text).map(|(_, operator)| operator).collect::<Vec<_>>(), found, "{text}");
        }
    }
}
