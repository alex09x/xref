/*
 * xref — Ultra blazing fast cross-references of an x86-64 ELF binary
 * Copyright (c) 2026 Alexander Panasenko
 *
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A `return value;` in a try block is a store into a local, a `leave`, and `return local;` behind
//! the statement. Starting with v0.14.6 it reads as the `return` it was.

use super::Lifter;
use super::flow::{Flow, Returned};
use super::idioms::{assignment, closing, has_word, pad};

impl Lifter<'_> {
    pub(super) fn return_local(&self, slot: usize) -> String {
        let name = self.names.local(slot);
        let value = self.return_type().map_or_else(|| name.clone(), |ty| self.typed(&ty, name.clone()));
        format!("return {value};")
    }

    /// The statement that goes from `from` to `exit`, when the code there only returns.
    pub(super) fn leaving(&self, flow: &Flow<'_>, from: u32, exit: Option<u32>) -> Option<String> {
        Some(match flow.returned(from, exit?)? {
            Returned::Nothing => "return;".to_owned(),
            Returned::Local(slot) => self.return_local(slot),
        })
    }

    /// `V_2 = value; return V_2;` as `return value;` for a local of the type the method returns, when
    /// no `finally` reads it.
    pub(super) fn fold_returns(&self, lines: &mut Vec<String>) {
        let Some(returns) = self.return_type() else { return };
        let locals: Vec<String> = (self.names.local_types.iter().enumerate())
            .filter(|(_, ty)| **ty == returns)
            .map(|(slot, _)| self.names.local(slot))
            .collect();
        let late: Vec<usize> = (0..lines.len())
            .filter(|&at| matches!(lines[at].trim(), "} finally {" | "} fault {"))
            .flat_map(|at| at..closing(lines, at).unwrap_or(lines.len()))
            .collect();
        let mut at = 0;
        while at + 1 < lines.len() {
            let folded = assignment(&lines[at]).and_then(|(name, value)| {
                let returned =
                    lines[at + 1].trim() == format!("return {name};") && pad(&lines[at]) == pad(&lines[at + 1]);
                let read_later = || late.iter().any(|&line| lines.get(line).is_some_and(|line| has_word(line, name)));
                (returned && locals.iter().any(|local| local == name) && !read_later())
                    .then(|| format!("{}return {value};", " ".repeat(pad(&lines[at]))))
            });
            if let Some(line) = folded {
                lines[at] = line;
                // The line goes empty for now: `late` holds places in the listing.
                lines[at + 1].clear();
            }
            at += 1;
        }
        lines.retain(|line| !line.is_empty());
    }
}
