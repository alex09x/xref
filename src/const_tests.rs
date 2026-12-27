/*
 * XRef — branches whose condition is a constant in the binary (#520)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Compilers leave tests of constants in the code: `xor ecx, ecx; test cl, cl; je`. The listing takes
//! the way that the program takes, and a comment names the code that never runs.

use crate::cfg::{Block, Term};
use crate::reduce::{reachable, trim_parens};

/// The number that `text` is after its casts, and whether one of them makes it signed.
fn number(text: &str) -> Option<(i128, bool)> {
    let text = trim_parens(text.trim());
    if let Some(rest) = text.strip_prefix('(') {
        let (ty, rest) = rest.split_once(')')?;
        let (value, _) = number(rest)?;
        let bits: u32 = ty.get(1..)?.parse().ok().filter(|bits| matches!(bits, 8 | 16 | 32 | 64))?;
        let low = value & ((1 << bits) - 1);
        return match ty.get(..1)? {
            "u" => Some((low, false)),
            "i" => Some((if low >> (bits - 1) == 0 { low } else { low - (1 << bits) }, true)),
            _ => None,
        };
    }
    let (negative, digits) = text.strip_prefix('-').map_or((false, text), |digits| (true, digits));
    let value = match digits.strip_prefix("0x") {
        Some(hex) => i128::from(u64::from_str_radix(hex, 16).ok()?),
        None => i128::from(digits.parse::<u64>().ok()?),
    };
    Some((if negative { -value } else { value }, false))
}

/// What the condition `text` is when it has no variable in it.
pub fn value(text: &str) -> Option<bool> {
    let text = trim_parens(text.trim());
    if let Some(inner) = text.strip_prefix("!(").and_then(|rest| rest.strip_suffix(')')) {
        return value(inner).map(|holds| !holds);
    }
    for op in [" == ", " != ", " <= ", " >= ", " < ", " > "] {
        let Some((left, right)) = text.split_once(op) else { continue };
        let ((left, left_signed), (right, right_signed)) = (number(left)?, number(right)?);
        // Without a cast the registers compare as unsigned numbers.
        let wide = |value: i128| if left_signed || right_signed { value } else { value & i128::from(u64::MAX) };
        let (left, right) = (wide(left), wide(right));
        return Some(match op.trim() {
            "==" => left == right,
            "!=" => left != right,
            "<=" => left <= right,
            ">=" => left >= right,
            "<" => left < right,
            _ => left > right,
        });
    }
    number(text).map(|(value, _)| value != 0)
}

/// Takes the way that each branch on a constant takes. `last` gives the address of the last instruction
/// before an address, `end` is where the function ends, and `keep` says that a range holds an instruction
/// the reader asked for.
pub fn fold(blocks: &mut [Block], last: &dyn Fn(u64) -> u64, end: u64, keep: &dyn Fn(u64, u64) -> bool) {
    for at in 0..blocks.len() {
        let Term::Cond { cond, target, .. } = &blocks[at].term else { continue };
        let Some(holds) = value(cond) else { continue };
        let taken = if holds { Term::Jump(*target) } else { Term::Fall };
        if taken == Term::Fall && at + 1 == blocks.len() {
            continue;
        }
        let behind = |index: usize| blocks.get(index + 1).map_or(end, |next| next.start);
        let before = reachable(blocks);
        let branch = last(behind(at));
        let kept = std::mem::replace(&mut blocks[at].term, taken);
        let after = reachable(blocks);
        let mut dead: Vec<(u64, u64)> = Vec::new();
        for index in (0..blocks.len()).filter(|&index| before[index] && !after[index]) {
            let (start, stop) = (blocks[index].start, blocks.get(index + 1).map_or(end, |next| next.start));
            match dead.last_mut() {
                Some(range) if range.1 == start => range.1 = stop,
                _ => dead.push((start, stop)),
            }
        }
        if dead.iter().any(|&(start, stop)| keep(start, stop)) {
            blocks[at].term = kept;
            continue;
        }
        if !dead.is_empty() {
            let ranges: Vec<String> = dead.iter().map(|(start, stop)| format!("{start:#x}..{stop:#x}")).collect();
            let runs = if ranges.len() == 1 { "runs" } else { "run" };
            let ranges = ranges.join(", ");
            blocks[at].stmts.push(format!("/* {branch:#x}: the binary tests a constant, {ranges} never {runs} */"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{fold, value};
    use crate::cfg::{Block, Term};

    #[test]
    fn a_condition_without_a_variable_has_a_value() {
        for text in
            ["0 == 0", "4711 != 0", "(i64)-5 < (i64)3", "-1 > 5", "(u8)0x100 == 0", "!(0 != 0)", "(i8)0xff < 0", "1"]
        {
            assert_eq!(value(text), Some(true), "{text}");
        }
        for text in ["0 != 0", "(i64)5 < (i64)-3", "3 >= 0x4000", "0"] {
            assert_eq!(value(text), Some(false), "{text}");
        }
        for text in ["v_1 == 0", "(u64)v_1 != 0", "0 == 0 || v_1 == 2", "cc_e", "*(u32 *)0x1000 == 0", "isnan(0)"] {
            assert_eq!(value(text), None, "{text}");
        }
    }

    fn blocks() -> Vec<Block> {
        let block = |start, stmt: &str, term| Block { start, stmts: vec![stmt.to_owned()], term };
        let cond = Term::Cond { cond: "0 == 0".to_owned(), neg: "0 != 0".to_owned(), target: 0x20 };
        vec![block(0, "a;", cond), block(0x10, "b;", Term::Fall), block(0x20, "c;", Term::Return("return;".to_owned()))]
    }

    #[test]
    fn the_way_not_taken_is_left_out_with_a_comment() {
        let mut folded = blocks();
        fold(&mut folded, &|at| at - 2, 0x30, &|_, _| false);
        assert!(folded[0].term == Term::Jump(0x20));
        assert_eq!(folded[0].stmts[1], "/* 0xe: the binary tests a constant, 0x10..0x20 never runs */");
        // The reader asked for an instruction in it.
        let mut kept = blocks();
        fold(&mut kept, &|at| at - 2, 0x30, &|start, _| start == 0x10);
        assert!(matches!(kept[0].term, Term::Cond { .. }) && kept[0].stmts.len() == 1);
    }
}
