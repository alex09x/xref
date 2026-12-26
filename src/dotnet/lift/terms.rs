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
                let (cond, neg) = if name.starts_with("brtrue") || name.starts_with("brfalse") {
                    let value = self.pop_value();
                    let want = name.starts_with("brtrue");
                    (self.truth(&value, want), self.truth(&value, !want))
                } else {
                    let right = self.pop_value();
                    let left = self.pop_value();
                    let (op, opposite) = comparison(name);
                    let (left, right) = self.named_constants(op, left, right);
                    (format!("{left} {op} {right}"), format!("{left} {opposite} {right}"))
                };
                // The values below were computed before the condition, and are assigned before it.
                self.settle(0);
                self.hand_over(flow, *target, false);
                if let Some(next) = next {
                    self.hand_over(flow, next, true);
                }
                Term::Cond { cond, neg, target: keys::target(&self.frames, *target) }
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
