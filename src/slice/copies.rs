/*
 * XRef Code — Label and goto dependencies in slices
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! `v_5 = slot_8;` behind `slot_8 = v_5;` changes nothing: compilers put a register on the stack
//! before a call and take it back. Such a line would bring the conditions around it into a slice.

use super::effects::Effects;

fn is_name(text: &str) -> bool {
    !text.starts_with(|c: char| c.is_ascii_digit()) && text.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// `a = b;` of two plain names.
fn copy(code: &str) -> Option<(&str, &str)> {
    code.strip_suffix(';')?.split_once(" = ").filter(|(a, b)| is_name(a) && is_name(b))
}

/// The copies between two variables that hold the same value on every way there.
pub(super) fn without_effect(code: &[&str], lines: &[Effects], before: &[Vec<usize>]) -> Vec<usize> {
    let copies: Vec<Option<(&str, &str)>> = code.iter().map(|code| copy(code)).collect();
    let same = |line: usize, (a, b): (&str, &str)| {
        let (mut seen, mut open) = (vec![false; code.len()], vec![line]);
        while let Some(at) = open.pop() {
            if before[at].is_empty() {
                return false;
            }
            for &from in &before[at] {
                if std::mem::replace(&mut seen[from], true)
                    || matches!(copies[from], Some(c) if c == (a, b) || c == (b, a))
                {
                    continue;
                }
                if lines[from].sets.iter().chain(&lines[from].may_set).any(|name| name == a || name == b) {
                    return false;
                }
                open.push(from);
            }
        }
        true
    };
    (0..code.len()).filter(|&line| copies[line].is_some_and(|pair| same(line, pair))).collect()
}
