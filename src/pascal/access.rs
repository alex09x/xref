/*
 * XRef — the accesses of pseudo-C that name Free Pascal fields: reads, addresses and chains (#328)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! `*(T *)(BASE + OFF)` reads a field, `BASE + OFF` standing alone takes its address, and BASE is a
//! chain `var->A.B`.

/// The address `BASE + OFF` whose ` + ` is at `plus` in `line`, when it stands alone: in its own
/// parentheses (not a cast's), as a call argument, or as an assigned value. Its span (the
/// parentheses included when they are its own), BASE and OFF.
pub fn address(line: &str, plus: usize) -> Option<(usize, usize, &str, u64)> {
    let bytes = line.as_bytes();
    let start = line[..plus].rfind(['(', ' ']).map_or(0, |at| at + 1);
    let base = &line[start..plus];
    if base.is_empty() || chain_len(base) != base.len() {
        return None;
    }
    let digits = line[plus + 3..].bytes().take_while(u8::is_ascii_alphanumeric).count();
    let offset = super::c_names::parse_offset(&line[plus + 3..plus + 3 + digits])?;
    let after = plus + 3 + digits;
    let before = start.checked_sub(1).map(|at| bytes[at]);
    let previous = start.checked_sub(2).map(|at| bytes[at]);
    match (before, previous, bytes.get(after)) {
        // `(BASE + OFF)` grouping, not `*(T *)(BASE + OFF)` nor a call `f(BASE + OFF, ...)`.
        (Some(b'('), previous, Some(b')')) if previous.is_none_or(|b| !is_word(b) && b != b')') => {
            Some((start - 1, after + 1, base, offset))
        }
        // An argument: `f(BASE + OFF)`, `f(x, BASE + OFF)`.
        (Some(b'('), Some(b), Some(b')' | b',')) if is_word(b) => Some((start, after, base, offset)),
        (Some(b' '), Some(b',' | b'='), Some(b')' | b',' | b';')) => Some((start, after, base, offset)),
        _ => None,
    }
}

/// `*(T *)(BASE + OFF)` at the start of `text`: BASE, OFF and the length of the access.
pub fn deref(text: &str) -> Option<(&str, u64, usize)> {
    let rest = text.strip_prefix("*(")?;
    let ty = rest.find(" *)(")?;
    if ty == 0 || !rest[..ty].bytes().all(is_word) {
        return None;
    }
    let inner = &rest[ty + 4..];
    let base_len = chain_len(inner);
    let after = inner[base_len..].strip_prefix(" + ")?;
    let digits = after.find(')')?;
    let offset = super::c_names::parse_offset(&after[..digits])?;
    let end = 2 + ty + 4 + base_len + 3 + digits + 1;
    (base_len > 0).then(|| (&inner[..base_len], offset, end))
}

/// The length of a chain `name([index])?((->|.)name([index])?)*` at the start of `text`, an index
/// being a name or a number.
pub fn chain_len(text: &str) -> usize {
    let bytes = text.as_bytes();
    let word = |from: usize| bytes.get(from..).map_or(0, |rest| rest.iter().take_while(|&&b| is_word(b)).count());
    let index = |from: usize| {
        let inner = if bytes.get(from) == Some(&b'[') { word(from + 1) } else { 0 };
        if inner > 0 && bytes.get(from + 1 + inner) == Some(&b']') { inner + 2 } else { 0 }
    };
    let mut at = word(0);
    if at > 0 {
        at += index(at);
    }
    while at > 0 {
        let link = if bytes.get(at..at + 2) == Some(b"->".as_slice()) {
            2
        } else if bytes.get(at) == Some(&b'.') {
            1
        } else {
            break;
        };
        let next = word(at + link);
        if next == 0 {
            break;
        }
        at += link + next;
        at += index(at);
    }
    at
}

pub const fn is_word(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

#[cfg(test)]
mod tests {
    use super::{address, chain_len, deref};

    #[test]
    fn accesses_and_chains_are_read_whole() {
        assert_eq!(chain_len("arg_0->Market + 8"), 13);
        assert_eq!(chain_len("v_3)"), 3);
        assert_eq!(chain_len("->x"), 0);
        assert_eq!(chain_len("arg_0->FList[v_2] + 8"), 17);
        assert_eq!(chain_len("a[v_2"), 1);
        assert_eq!(deref("*(f64 *)(arg_0->Market + 0x10) * 2"), Some(("arg_0->Market", 0x10, 30)));
        assert_eq!(deref("*(u64 *)(*(u64 *)(arg_0 + 8) + 16)"), None);
        assert_eq!(deref("*(const u8 *)(arg_0 + 8)"), None);
    }

    #[test]
    fn an_address_stands_alone_in_parentheses_an_argument_or_an_assignment() {
        fn at(line: &str) -> Option<(&str, &str, u64)> {
            address(line, line.find(" + ").unwrap_or_default())
                .map(|(start, end, base, offset)| (&line[start..end], base, offset))
        }
        assert_eq!(at("  ptr_1 = (arg_0 + 0x28);"), Some(("(arg_0 + 0x28)", "arg_0", 0x28)));
        assert_eq!(at("  Grow(v_3, arg_0 + 0x10);"), Some(("arg_0 + 0x10", "arg_0", 0x10)));
        assert_eq!(at("  Grow(arg_0 + 16, 1);"), Some(("arg_0 + 16", "arg_0", 16)));
        assert_eq!(at("  ptr_1 = arg_0 + 8;"), Some(("arg_0 + 8", "arg_0", 8)));
        // A read is not an address, nor a sum inside a larger expression.
        assert_eq!(at("  x = *(u8 *)(arg_0 + 8);"), None);
        assert_eq!(at("  x = (arg_0 + 8) * 2;"), Some(("(arg_0 + 8)", "arg_0", 8)));
        assert_eq!(at("  x = y * (arg_0 + 8 - z);"), None);
    }
}
