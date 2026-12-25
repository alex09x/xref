/*
 * XRef — a method's IL read once into the steps the evaluator's inner loop runs (#439)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A protector's initializer runs hundreds of millions of instructions over a few hundred methods.
//! Each method is read once, on its first run, into one `Step` per instruction: the operator, the
//! slot, the constant, and the index a branch goes to. A step holds only what works the same
//! whatever the evaluator's mode; an instruction with no step of its own is `Step::Named`, and the
//! evaluator reads it by its name (`exec`), as it does when a step finds operands it does not take.

use std::sync::OnceLock;

use super::Analysis;
use super::fold::Const;
use super::operator::{One, Real, Two};
use super::pinned;
use super::runtime::Elem;
use super::walk::{ldc, short_value};
use crate::dotnet::il::{Instruction, Operand};

/// One instruction as the inner loop runs it. Branch targets are indexes into the method's steps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Run by its name.
    Named,
    Nop,
    Const(Const),
    Null,
    Dup,
    Pop,
    LoadArg(u16),
    StoreArg(u16),
    LoadLocal(u16),
    StoreLocal(u16),
    Two(Two),
    One(One),
    Real(Real),
    /// `conv.i`, `conv.u`: a native-size index or pointer, kept as it is.
    Native,
    Jump(u32),
    /// `brtrue` (true) or `brfalse` (false).
    JumpIf(bool, u32),
    /// A comparison, and whether the branch is taken when it fails.
    JumpTwo(Two, bool, u32),
    /// The index of the target list in `Lowered::switches`.
    Switch(u32),
    Length,
    LoadElement,
    StoreElement,
    /// `ldind` of this many bytes, signed or not, and `stind`.
    LoadIndirect(u8, bool),
    StoreIndirect(u8),
    /// A `call` of a method of the assembly that has a body: its index in `Lowered::calls`.
    Call(u32),
    Return,
}

/// A method of the assembly a `call` names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Callee {
    pub token: u32,
    /// The row of its type.
    pub owner: u32,
    /// The values it takes from the stack, `this` included.
    pub takes: usize,
    pub has_this: bool,
    /// Whether it returns a value.
    pub returns: bool,
}

/// A method read for the evaluator.
#[derive(Debug, Default)]
pub struct Lowered {
    /// One step for each instruction.
    pub steps: Vec<Step>,
    pub switches: Vec<Vec<u32>>,
    pub calls: Vec<Callee>,
    /// The types of its locals, and the kind of value each starts with.
    pub types: Vec<String>,
    pub locals: Vec<Elem>,
}

impl Lowered {
    /// The steps of `code`, a method whose locals have `types`; `callee` finds what a call names.
    fn new(code: &[Instruction], types: Vec<String>, callee: impl Fn(u32) -> Option<Callee>) -> Self {
        let mut method = Self { locals: types.iter().map(|ty| Elem::of(ty)).collect(), types, ..Self::default() };
        method.steps.reserve_exact(code.len());
        for instruction in code {
            let step = match (instruction.name, &instruction.operand) {
                ("call", Operand::Token(token)) => callee(*token).and_then(|callee| {
                    method.calls.push(callee);
                    u32::try_from(method.calls.len() - 1).ok().map(Step::Call)
                }),
                ("switch", Operand::Targets(targets)) => {
                    let list: Option<Vec<u32>> = targets.iter().map(|&target| jump(code, target)).collect();
                    list.and_then(|list| {
                        method.switches.push(list);
                        u32::try_from(method.switches.len() - 1).ok().map(Step::Switch)
                    })
                }
                _ => step(instruction, code),
            };
            method.steps.push(step.unwrap_or(Step::Named));
        }
        method
    }
}

/// The methods read so far, by row - 1.
pub type Methods = Vec<OnceLock<Box<Lowered>>>;

impl Analysis<'_> {
    /// The method in `MethodDef` row `row`, read on its first use.
    pub(super) fn lower(&self, row: u32) -> Option<&Lowered> {
        let index = row.checked_sub(1)? as usize;
        let method = self.assembly.methods.get(index)?;
        let read = || Box::new(Lowered::new(self.code(row), self.assembly.locals(method), |token| self.callee(token)));
        Some(self.lowered.get(index)?.get_or_init(read))
    }

    /// The method of the assembly a `call` of `token` runs as it is. One the evaluator answers
    /// itself or never calls, a static constructor, stays with its name.
    fn callee(&self, token: u32) -> Option<Callee> {
        let token = self.own_member(self.generic_target(token));
        let method = self.assembly.method(token).filter(|method| method.body.is_some())?;
        if matches!(method.name.as_str(), ".cctor" | "TryGetValue") {
            return None;
        }
        let sig = self.assembly.method_sig(token)?;
        let takes = sig.params.len() + usize::from(sig.has_this);
        Some(Callee { token, owner: method.owner, takes, has_this: sig.has_this, returns: sig.ret != "void" })
    }
}

/// The step of `instruction`, one of `code`; `None` for one that runs by its name.
fn step(instruction: &Instruction, code: &[Instruction]) -> Option<Step> {
    let name = instruction.name;
    if let Some(value) = ldc(instruction) {
        return Some(Step::Const(value));
    }
    Some(match (name, &instruction.operand) {
        ("nop", _) => Step::Nop,
        ("ldnull", _) => Step::Null,
        ("dup", _) => Step::Dup,
        ("pop", _) => Step::Pop,
        ("ret", _) => Step::Return,
        ("conv.i" | "conv.u", _) => Step::Native,
        ("ldlen", _) => Step::Length,
        (_, Operand::Target(target)) => return branch(name, jump(code, *target)?),
        _ => {
            return Two::named(name)
                .map(Step::Two)
                .or_else(|| One::named(name).map(Step::One))
                .or_else(|| Real::named(name).map(Step::Real))
                .or_else(|| family(instruction));
        }
    })
}

/// The index of the instruction at the IL offset `target`.
fn jump(code: &[Instruction], target: u32) -> Option<u32> {
    let index = code.binary_search_by_key(&target, |instruction| instruction.offset).ok()?;
    u32::try_from(index).ok()
}

fn branch(name: &str, target: u32) -> Option<Step> {
    Some(match name {
        "br" | "br.s" | "leave" | "leave.s" => Step::Jump(target),
        "brtrue" | "brtrue.s" => Step::JumpIf(true, target),
        "brfalse" | "brfalse.s" => Step::JumpIf(false, target),
        _ => return Two::branch(name).map(|(test, negate)| Step::JumpTwo(test, negate, target)),
    })
}

/// The step of an instruction its opcode family names: slots, array elements, indirect loads.
fn family(instruction: &Instruction) -> Option<Step> {
    let name = instruction.name;
    let slot = || match instruction.operand {
        Operand::Var(index) => Some(index),
        Operand::None => short_value(name).and_then(|value| u16::try_from(value).ok()),
        _ => None,
    };
    let (family, kind) = name.split_once('.').unwrap_or((name, ""));
    // A float is kept by its bits: its load and store stay with their names.
    let width = || {
        let float = matches!(kind, "r4" | "r8");
        pinned::width(name).filter(|_| !float).and_then(|width| u8::try_from(width).ok())
    };
    Some(match family {
        "ldarg" => Step::LoadArg(slot()?),
        "starg" => Step::StoreArg(slot()?),
        "ldloc" => Step::LoadLocal(slot()?),
        "stloc" => Step::StoreLocal(slot()?),
        "ldelem" => Step::LoadElement,
        "stelem" => Step::StoreElement,
        "ldind" => Step::LoadIndirect(width()?, kind.starts_with('i')),
        "stind" => Step::StoreIndirect(width()?),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::{Callee, Lowered, Step};
    use crate::dotnet::deobf::fold::Const;
    use crate::dotnet::deobf::operator::Two;
    use crate::dotnet::deobf::runtime::Elem;
    use crate::dotnet::il::{Instruction, Operand};

    #[test]
    fn a_method_is_read_into_steps_with_branch_targets_as_indexes() {
        let at = |offset, name, operand| Instruction { offset, code: 0, name, operand };
        let code = [
            at(0, "ldarg.1", Operand::None),
            at(1, "ldc.i4.s", Operand::Int(-5)),
            at(3, "add", Operand::None),
            at(4, "stloc.s", Operand::Var(7)),
            at(6, "ldloc.0", Operand::None),
            at(7, "switch", Operand::Targets(vec![0, 6])),
            at(20, "bge.un.s", Operand::Target(4)),
            at(22, "br", Operand::Target(5)),
            at(27, "ldloca.s", Operand::Var(1)),
            at(29, "call", Operand::Token(0x0600_0001)),
            at(34, "ldind.i2", Operand::None),
            at(35, "stind.r4", Operand::None),
            at(36, "ldelema", Operand::Token(0x0100_0001)),
            at(41, "call", Operand::Token(0x0600_0002)),
            at(46, "ret", Operand::None),
        ];
        let own = Callee { token: 0x0600_0002, owner: 1, takes: 2, has_this: true, returns: false };
        let method = Lowered::new(&code, vec!["int".to_owned(), "string".to_owned()], |token| {
            (token == own.token).then_some(own)
        });
        assert_eq!(
            method.steps,
            [
                Step::LoadArg(1),
                Step::Const(Const::I32(-5)),
                Step::Two(Two::Add),
                Step::StoreLocal(7),
                Step::LoadLocal(0),
                Step::Switch(0),
                Step::JumpTwo(Two::CltUn, true, 3),
                // No instruction starts at IL_0005.
                Step::Named,
                Step::Named,
                Step::Named,
                Step::LoadIndirect(2, true),
                Step::Named,
                Step::Named,
                Step::Call(0),
                Step::Return,
            ]
        );
        assert_eq!(method.switches, [vec![0, 4]]);
        assert_eq!(method.calls, [own]);
        assert_eq!(method.locals, [Elem::I4, Elem::Ref]);
    }
}
