/*
 * xref — Ultra blazing fast cross-references of an x86-64 ELF binary
 * Copyright (c) 2026 Alexander Panasenko
 *
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! The text of a loop from its body: which of `do`, `while (1)` and `while` says where a jump to
//! the head of the loop goes.

use crate::cfg::indent;
use crate::cond::trim_parens;
use crate::loops::rewrite_continues;
use crate::text_lines::strip_trailing_continue_label;

fn enclosed(head: String, body: &[String], close: String) -> Vec<String> {
    let mut out = vec![head];
    out.extend(indent(body));
    out.push(close);
    out
}

/// A loop from `head` that runs again while `cond` holds after its body. `continue;` in a `do`
/// goes to the test, so a loop with a jump to its head from inside the body is a `while (1)` that
/// leaves with a `break;` at its end.
pub fn tested_at_end(mut body: Vec<String>, head: u64, cond: &str, neg: &str) -> Vec<String> {
    if rewrite_continues(&mut body, head) {
        body.push(format!("if ({}) break;", trim_parens(neg)));
        return enclosed("while (1) {".to_owned(), &body, "}".to_owned());
    }
    strip_trailing_continue_label(&mut body);
    enclosed("do {".to_owned(), &body, format!("}} while ({});", trim_parens(cond)))
}

/// A loop from `head` that runs while `cond` holds before its body, or for ever.
pub fn tested_at_head(mut body: Vec<String>, head: u64, cond: &str) -> Vec<String> {
    rewrite_continues(&mut body, head);
    strip_trailing_continue_label(&mut body);
    if body.last().is_some_and(|line| line == "continue;") {
        body.pop();
    }
    enclosed(format!("while ({}) {{", trim_parens(cond)), &body, "}".to_owned())
}
