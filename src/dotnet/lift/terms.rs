/*
 * xref — Ultra blazing fast cross-references of an x86-64 ELF binary
 * Copyright (c) 2026 Alexander Panasenko
 *
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! The instruction at the end of a basic block as the way the block goes on: a jump, a condition, a
//! `switch`, or a statement that leaves the method.

use super::super::il::{Instruction, Operand};
use super::conditions::comparison;
use super::flow::Flow;
use super::iterator::YIELD_BREAK;
use super::order::Uses;
use super::{Lifter, keys};
use crate::cfg::Term;

impl Lifter<'_> {
    /// The end of a block that the instruction at `index` makes, if it ends one.
    pub(super) fn terminator(&mut self, flow: &Flow<'_>, index: usize) -> Option<Term> {
        let code = flow.code;
        let instruction = &code[index];
        let name = instruction.name;
        let next = code.get(index + 1).map(|next| next.offset);
        self.uses = Uses::default();
        let term = match (&instruction.operand, name) {
            (_, "ret") => {
                let text = match self.return_type() {
                    Some(ty) if ty != "void" => {
                        let value = self.pop();
                        format!("return {};", self.typed(&ty, value))
                    }
                    _ => "return;".to_owned(),
                };
                Term::Return(text)
            }
            (_, "throw") => Term::Return(format!("throw {};", self.pop())),
            (_, YIELD_BREAK) => Term::Return("yield break;".to_owned()),
            (_, "rethrow") => Term::Return("throw;".to_owned()),
            (_, "endfilter") => Term::Return(format!("return {}; // the filter's answer", self.pop())),
            (_, "endfinally") => Term::Jump(keys::end_of(&self.frames)),
            (Operand::Target(target), "leave" | "leave.s") => flow.stored_return(index).map_or_else(
                || Term::Jump(keys::target(&self.frames, *target)),
                |local| Term::Return(self.return_local(local)),
            ),
            (Operand::Target(target), "br" | "br.s") => {
                self.hand_over(flow, *target, false);
                Term::Jump(keys::target(&self.frames, *target))
            }
            (Operand::Target(target), _) if name.starts_with('b') => {
                let (cond, neg, known) = if name.starts_with("brtrue") || name.starts_with("brfalse") {
                    let value = self.pop_value();
                    let want = name.starts_with("brtrue");
                    let known = literal(&value.text).map(|v| (v != 0) == want);
                    (self.truth(&value, want), self.truth(&value, !want), known)
                } else {
                    let right = self.pop_value();
                    let left = self.pop_value();
                    let (op, opposite) = comparison(name);
                    let known = compare(name, op, literal(&left.text), literal(&right.text));
                    let (left, right) = self.named_constants(op, left, right);
                    (format!("{left} {op} {right}"), format!("{left} {opposite} {right}"), known)
                };
                // The values below were computed before the condition, and are assigned before it.
                self.settle(0);
                self.hand_over(flow, *target, false);
                if let Some(next) = next {
                    self.hand_over(flow, next, true);
                }
                // A test on values the obfuscator fixed has one answer, so only its arm stays (#518).
                // A clean assembly keeps the test, which documents a choice of its author.
                match (known, next) {
                    (Some(true), _) if self.deobf.obfuscated() => Term::Jump(keys::target(&self.frames, *target)),
                    (Some(false), Some(next)) if self.deobf.obfuscated() => {
                        Term::Jump(keys::target(&self.frames, next))
                    }
                    _ => Term::Cond { cond, neg, target: keys::target(&self.frames, *target) },
                }
            }
            (Operand::Targets(targets), "switch") => {
                let value = self.pop_value();
                let (value, names) = self.switched(value, targets.len());
                // The default case: what follows, or where a `br` right after the switch goes.
                let default = match code.get(index + 1) {
                    Some(Instruction { operand: Operand::Target(target), name: "br" | "br.s", .. }) => Some(*target),
                    other => other.map(|next| next.offset),
                };
                self.settle(0);
                let mut arms: Vec<u64> = Vec::new();
                for target in targets.iter().chain(&default) {
                    let saved = self.stack.clone();
                    self.hand_over(flow, *target, false);
                    self.stack = saved;
                    arms.push(keys::target(&self.frames, *target));
                }
                if let Some(next) = next {
                    self.hand_over(flow, next, true);
                }
                // The number of cases, which is the number of the default case, and the names of theirs.
                let cases = u64::try_from(targets.len()).unwrap_or(u64::MAX) | names << 32;
                Term::Switch { idx: value, base: if default.is_some() { cases } else { u64::MAX }, arms }
            }
            _ => return None,
        };
        if matches!(term, Term::Return(_)) || matches!(name, "leave" | "leave.s" | "endfinally") {
            self.stack.clear();
        }
        Some(term)
    }
}

/// The integer a literal text stands for: a number, `true`, `false` or `null`.
fn literal(text: &str) -> Option<i64> {
    match text {
        "true" => return Some(1),
        "false" | "null" => return Some(0),
        _ => {}
    }
    let (negative, digits) = text.strip_prefix('-').map_or((false, text), |rest| (true, rest));
    let digits = digits.trim_end_matches(['L', 'U', 'l', 'u']);
    let value = match digits.strip_prefix("0x") {
        Some(hex) => i64::from_str_radix(hex, 16).ok()?,
        None if !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) => digits.parse().ok()?,
        None => return None,
    };
    Some(if negative { value.checked_neg()? } else { value })
}

/// Whether the comparison `op` of branch `name` holds for two literals. An unsigned one of a
/// negative literal is left alone, since its width is not known here.
fn compare(name: &str, op: &str, left: Option<i64>, right: Option<i64>) -> Option<bool> {
    let (left, right) = (left?, right?);
    if name.contains(".un") && (left < 0 || right < 0) {
        return None;
    }
    match op {
        "==" => Some(left == right),
        "!=" => Some(left != right),
        "<" => Some(left < right),
        "<=" => Some(left <= right),
        ">" => Some(left > right),
        ">=" => Some(left >= right),
        _ => None,
    }
}
