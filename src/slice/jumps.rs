/*
 * XRef Code — Label and goto dependencies in slices
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! The lines a loop or a `case` of a slice needs to read right: a `break` or `continue` that is left
//! out makes another one look unconditional, and code without its `case` belongs to the one above.

use std::collections::HashMap;
use std::ops::Range;

use crate::slice_parse::{BlockSpan, strip_comment};

/// Lines that a slice keeps when it has one of `with`.
pub(super) struct Needed {
    pub(super) with: Range<usize>,
    pub(super) lines: Vec<usize>,
}

fn is_loop(code: &str) -> bool {
    ["while ", "do {", "for "].iter().any(|word| code.starts_with(word))
}

fn is_switch(code: &str) -> bool {
    code.starts_with("switch ")
}

fn is_case(code: &str) -> bool {
    code.starts_with("case ") || code.starts_with("default:")
}

/// `jump` alone, or as in `if (x) break;`.
fn jumps(code: &str, jump: &str) -> bool {
    code == jump || (code.starts_with("if ") && code.ends_with(&format!(") {jump}")))
}

/// What the loops and the arms of each `switch` need. The `break` of a `switch` belongs to its arm, a
/// `continue` in one to the loop around it.
pub(super) fn needed(lines: &[&str], spans: &[BlockSpan]) -> Vec<Needed> {
    let code: Vec<&str> = lines.iter().map(|line| strip_comment(line)).collect();
    let inside = |index: usize, holds: &dyn Fn(&str) -> bool| {
        let around = spans.iter().filter(|span| span.open < index && index < span.close && holds(code[span.open]));
        around.max_by_key(|span| span.open)
    };
    let mut loops: HashMap<usize, Vec<usize>> = HashMap::new();
    let mut arms: Vec<Needed> = Vec::new();
    for (index, text) in code.iter().enumerate() {
        if is_case(text) {
            let Some(switch) = inside(index, &is_switch) else { continue };
            let next = (index + 1..switch.close)
                .find(|&at| is_case(code[at]) && inside(at, &is_switch).is_some_and(|other| other.open == switch.open));
            arms.push(Needed { with: index..next.unwrap_or(switch.close), lines: vec![index] });
        }
        let leaves = jumps(text, "break;");
        if !leaves && !jumps(text, "continue;") {
            continue;
        }
        let Some(holder) = inside(index, &|open| is_loop(open) || (leaves && is_switch(open))) else { continue };
        if is_loop(code[holder.open]) {
            loops.entry(holder.open).or_default().push(index);
        } else if let Some(arm) = arms.iter_mut().rev().find(|arm| arm.with.contains(&index)) {
            arm.lines.push(index);
        }
    }
    let of_loop = |span: &BlockSpan| Some(Needed { with: span.open..span.close + 1, lines: loops.remove(&span.open)? });
    arms.extend(spans.iter().filter_map(of_loop));
    arms
}
