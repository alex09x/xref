/*
 * XRef — the passes that take an async state machine out of its MoveNext (#415)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Each pass turns the instructions of one part of the state machine into `nop`s or into the
//! instructions `async_machine` adds; each returns `None` when its part does not have the shape
//! the C# compiler gives it.

use std::collections::{BTreeSet, HashMap};
use std::ops::RangeInclusive;

use super::super::super::assembly::Assembly;
use super::super::super::il::{Clause, Handler, Instruction, Operand};
use super::super::iterator::{Use, int_of, like, local_of};
use super::{AWAIT, AWAIT_VOID, BUILDER, RETURN, STATE, state};

/// The rewrite of one `MoveNext` under way.
pub(super) struct Work<'a> {
    pub assembly: &'a Assembly,
    pub code: &'a [Instruction],
    /// The field each instruction names.
    pub fields: &'a [Option<String>],
    /// The method each call names.
    pub calls: &'a [String],
    pub index_of: HashMap<u32, usize>,
    /// The local the state is copied to.
    pub state: u16,
    pub out: Vec<Instruction>,
    pub hidden: BTreeSet<usize>,
}

impl Work<'_> {
    pub fn nop(&mut self, range: RangeInclusive<usize>) {
        for slot in &mut self.out[range] {
            *slot = like(slot, "nop", Operand::None);
        }
    }

    /// Takes out the outer `catch (Exception e) { state = -2; builder.SetException(e); }` with its
    /// try; the clauses left.
    pub fn take_handler(&mut self, clauses: &[Clause]) -> Option<Vec<Clause>> {
        let code = self.code;
        let outer = clauses.iter().position(|clause| {
            matches!(clause.handler, Handler::Catch(_))
                && code.iter().zip(self.calls).any(|(instruction, call)| {
                    clause.handler_range.contains(&instruction.offset) && call.ends_with("::SetException")
                })
        })?;
        for (index, instruction) in code.iter().enumerate() {
            if clauses[outer].handler_range.contains(&instruction.offset) {
                if let Some((Use::Store, slot)) = local_of(instruction) {
                    self.hidden.insert(usize::from(slot));
                }
                self.nop(index..=index);
            }
        }
        let mut kept = clauses.to_vec();
        kept.remove(outer);
        Some(kept)
    }

    /// Turns each awaiter round-trip into an await; how many there are.
    pub fn take_awaits(&mut self) -> Option<usize> {
        let (code, calls) = (self.code, self.calls);
        let mut awaits = 0;
        for (index, call) in calls.iter().enumerate() {
            if !call.ends_with("::get_IsCompleted") || index < 3 {
                continue;
            }
            let awaiter = match (local_of(&code[index - 1]), local_of(&code[index - 2])) {
                (Some((Use::Address, a)), Some((Use::Store, b))) if a == b => a,
                _ => return None,
            };
            let (Operand::Target(target), "brtrue" | "brtrue.s") =
                (&code.get(index + 1)?.operand, code[index + 1].name)
            else {
                return None;
            };
            let resume = *self.index_of.get(target)?;
            let reads = matches!(local_of(code.get(resume)?), Some((Use::Address, slot)) if slot == awaiter);
            let suspends = calls.get(index..resume)?.iter().any(|call| call.contains("AwaitUnsafeOnCompleted"))
                || calls[index..resume].iter().any(|call| call.contains("AwaitOnCompleted"));
            if !reads
                || !suspends
                || !calls.get(resume + 1)?.ends_with("::GetResult")
                || !calls[index - 3].ends_with("::GetAwaiter")
            {
                return None;
            }
            self.nop(index - 2..=resume);
            let Operand::Token(token) = code[resume + 1].operand else { return None };
            let void = self.assembly.method_sig(token).is_some_and(|sig| sig.ret == "void");
            self.out[resume + 1] = like(&code[resume + 1], if void { AWAIT_VOID } else { AWAIT }, Operand::None);
            self.hidden.insert(usize::from(awaiter));
            // A struct awaitable kept in a local to call GetAwaiter on: `t = x.ConfigureAwait(false);`.
            if index >= 5
                && let (Some((Use::Address, a)), Some((Use::Store, b))) =
                    (local_of(&code[index - 4]), local_of(&code[index - 5]))
                && a == b
            {
                self.nop(index - 5..=index - 4);
                self.hidden.insert(usize::from(a));
            }
            awaits += 1;
        }
        Some(awaits)
    }

    /// Takes out the branches on the copy of the state, the stores to the state, and the builder
    /// around `SetResult`.
    pub fn take_state(&mut self) -> Option<()> {
        let (code, fields, state) = (self.code, self.fields, self.state);
        for index in 3..code.len() {
            // A branch on the copy of the state: the dispatch, or the guard of a finally.
            if let Some((Use::Load, slot)) = local_of(&code[index])
                && slot == state
            {
                let test = state::test(code, index)?;
                self.nop(index..=test.end);
                // A branch the first run takes stays as a jump (#503).
                if let Some(target) = test.jump {
                    self.out[test.end] = like(&code[test.end], "br", Operand::Target(target));
                }
            }
            // `this.<>1__state = state = k;` and `this.<>1__state = -2;`.
            if fields[index].as_deref() == Some(STATE) && code[index].name == "stfld" {
                let five = index >= 4
                    && code[index - 4].name == "ldarg.0"
                    && int_of(&code[index - 3]).is_some()
                    && code[index - 2].name == "dup"
                    && local_of(&code[index - 1]) == Some((Use::Store, state));
                if five {
                    self.nop(index - 4..=index);
                } else if code[index - 2].name == "ldarg.0" && int_of(&code[index - 1]).is_some() {
                    self.nop(index - 2..=index);
                }
            }
            // `this.<>t__builder.SetResult(v);`
            if self.calls[index].ends_with("::SetResult") {
                let at = |back: usize| index.checked_sub(back).map(|at| (code[at].name, fields[at].as_deref()));
                let on_this = |back: usize| at(back).is_some_and(|(name, _)| name == "ldarg.0");
                if at(1) == Some(("ldflda", Some(BUILDER))) && on_this(2) {
                    self.nop(index - 2..=index);
                } else if at(2) == Some(("ldflda", Some(BUILDER))) && on_this(3) {
                    self.nop(index - 3..=index - 2);
                    self.out[index] = like(&code[index], RETURN, Operand::None);
                } else {
                    return None;
                }
            }
        }
        Some(())
    }

    /// With the outer try gone, a `leave` outside every try `kept` is a jump, a jump over nothing
    /// but what was taken out falls through, and a jump into a run of nops lands where it starts,
    /// which is where a try ends.
    pub fn tidy_jumps(&mut self, kept: &[Clause]) {
        for instruction in &mut self.out {
            let inside = kept.iter().any(|clause| {
                clause.try_range.contains(&instruction.offset) || clause.handler_range.contains(&instruction.offset)
            });
            if !inside && instruction.name.starts_with("leave") {
                let jump = if instruction.name == "leave" { "br" } else { "br.s" };
                *instruction = like(instruction, jump, instruction.operand.clone());
            }
        }
        let out = &mut self.out;
        for index in 0..out.len() {
            if let ("br" | "br.s", Operand::Target(target)) = (out[index].name, &out[index].operand)
                && let Some(&to) = self.index_of.get(target)
                && to > index
                && out[index + 1..to].iter().all(|instruction| instruction.name == "nop")
            {
                out[index] = like(&out[index], "nop", Operand::None);
            }
        }
        for index in 0..out.len() {
            if let Operand::Target(target) = out[index].operand
                && let Some(&to) = self.index_of.get(&target)
            {
                // A jump back in a try stays in it, or the loop would read as one around it (#504).
                let from = out[index].offset;
                let opens = |offset: u32| {
                    kept.iter().any(|clause| {
                        (clause.try_range.start == offset && clause.try_range.contains(&from))
                            || (clause.handler_range.start == offset && clause.handler_range.contains(&from))
                    })
                };
                let start = (0..to)
                    .rev()
                    .take_while(|&at| out[at].name == "nop" && !opens(out[at + 1].offset))
                    .last()
                    .unwrap_or(to);
                out[index].operand = Operand::Target(out[start].offset);
            }
        }
    }

    /// Whether anything of the state machine is left.
    pub fn left(&self) -> bool {
        let pairs = self.out.iter().zip(self.code).zip(self.fields.iter().zip(self.calls));
        pairs.into_iter().any(|((now, before), (field, call))| {
            let machine =
                field.as_deref().is_some_and(|field| field == STATE || field == BUILDER || field.starts_with("<>u__"))
                    || call.contains("AwaitUnsafeOnCompleted")
                    || call.contains("AwaitOnCompleted")
                    || local_of(before).is_some_and(|(_, slot)| slot == self.state);
            now.name == before.name && machine && now.name != "nop"
        })
    }
}
