/*
 * XRef — variables of AArch64 pseudo-C that the text computes with
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! One register can hold an address on one way through a function and a number on another, and it has one variable. C has
//! no `^`, no `*` and no shift for a pointer, so a variable beside one of those is a number (#624).

/// The operators in front of a number. A pointer can stand behind a sum, and in front of a difference.
const BEFORE: [&str; 10] = [" ^ ", " & ", " | ", " * ", " / ", " % ", " << ", " >> ", " - ", "~"];
const BEHIND: [&str; 8] = [" ^ ", " & ", " | ", " * ", " / ", " % ", " << ", " >> "];

/// The bracket that closes the one at `open` in `text`.
fn closing(text: &str, open: usize) -> Option<usize> {
    let length = crate::divide::group_len(&text[open..])?;
    Some(open + length)
}

/// Whether C computes with what stands at `start..end` in `line` as a number.
fn is_operand(line: &str, mut start: usize, mut end: usize) -> bool {
    loop {
        let (before, behind) = (&line[..start], &line[end..]);
        if BEFORE.iter().any(|operator| before.ends_with(operator))
            || BEHIND.iter().any(|operator| behind.starts_with(operator))
        {
            return true;
        }
        // One of two values, `(v_1 < 3 ? v_2 : x7)`, a part of a sum, or the value in brackets.
        let one = [" ? ", " : ", " + "].iter().any(|part| before.ends_with(part))
            || [" + ", " - "].iter().any(|part| behind.starts_with(part))
            || before.ends_with('(') && behind.starts_with(')');
        if !one {
            return false;
        }
        let mut open = start;
        let around = loop {
            let Some(at) = line[..open].rfind('(') else { return false };
            match closing(line, at) {
                Some(close) if close > end => break (at, close),
                _ => open = at,
            }
        };
        // The brackets of a call or of a cast's operand belong to the word in front of them.
        if line[..around.0].ends_with(|c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | ')' | ']')) {
            return false;
        }
        (start, end) = around;
    }
}

/// `text` up to the end of the expression that it starts in.
fn operand(text: &str) -> &str {
    let mut depth = 0;
    let end = text.char_indices().find(|&(_, c)| {
        depth += i32::from(matches!(c, '(' | '[')) - i32::from(matches!(c, ')' | ']'));
        depth < 0 || depth == 0 && matches!(c, ';' | ',' | '?' | ':' | '<' | '>' | '=')
    });
    text[..end.map_or(text.len(), |(at, _)| at)].trim_end()
}

/// Whether the sum `text` has the variable `name` as a part.
fn adds(text: &str, name: &str) -> bool {
    let inner = crate::brackets::bare(text);
    let mut start = 0;
    let parts = crate::brackets::operators(inner).filter(|(_, operator)| matches!(*operator, "+" | "-"));
    let mut ends = parts.map(|(at, operator)| (at, at + operator.len() + 2));
    let mut is_part = |end: usize, next: usize| {
        let part = &inner[start..end];
        start = next;
        part == name || part.len() < text.len() && part.starts_with('(') && adds(part, name)
    };
    ends.any(|(end, next)| is_part(end, next)) || is_part(inner.len(), inner.len())
}

/// Whether `line` computes with the name `name` as a number somewhere.
pub fn computes(line: &str, name: &str) -> bool {
    let part = |c: char| c.is_ascii_alphanumeric() || c == '_';
    line.match_indices(name).any(|(at, _)| {
        let end = at + name.len();
        let whole = !line[..at].ends_with(part) && !line[end..].starts_with(part);
        // `x7 + (x2 + x7)` adds two addresses.
        let twice = || line[end..].strip_prefix(" + ").is_some_and(|rest| adds(operand(rest), name));
        whole && !line[..at].ends_with("*)") && (is_operand(line, at, end) || twice())
    })
}

#[cfg(test)]
mod tests {
    use super::computes;

    #[test]
    fn a_number_stands_beside_an_operator_that_a_pointer_has_not() {
        for (line, counts) in [
            ("x1 = (u32)((u32)(x2 + x4) ^ x7);", true),
            ("x4 = x4 - (*(u32 *)(x2 + 0x20) > 3 ? x6 : x7);", true),
            ("x4 = (x7) << 3;", true),
            ("x4 = ((x7 + (x6 >> 7)) & 3) << 2;", true),
            ("x4 = x7 + (x2 + x7);", true),
            ("x4 = x7 + ((x2 << 1) + x7);", true),
            ("x4 = x7 + *(u32 *)(x7 + 8);", false),
            ("x4 = x7 + f(x7);", false),
            ("if (x7 + 8 < x7) {", false),
            ("x4 = x7 + 0x20;", false),
            ("x4 = x7 - 8;", false),
            ("x4 = *(u8 *)x7 ^ 3;", false),
            ("x4 = f(x7) ^ 3;", false),
            ("x4 = *(u32 *)(x7 + 8) & 3;", false),
            ("x4 = x1 < 3 ? x2 : x7;", false),
            ("x4 = x71 ^ 3;", false),
        ] {
            assert_eq!(computes(line, "x7"), counts, "{line}");
        }
    }
}
