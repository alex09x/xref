/*
 * XRef — a symbolic walk over IL: the constants and method pointers on the stack (#371)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A straight walk over a method's instructions that keeps, for each stack slot, the constant or
//! method pointer it holds when that is known. Anything the walk does not model forgets the whole
//! stack, and so does a branch target, so what it reports is what holds on every path.

use std::collections::HashMap;

use super::fold::{self, Const};
use crate::dotnet::assembly::Assembly;
use crate::dotnet::il::{Instruction, Operand};

/// What a stack slot holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sym {
    Unknown,
    Const(Const),
    /// A method pointer (`ldftn`) or a delegate made from one.
    Method(u32),
    /// A static field (`ldsfld`) not known to hold a constant, or its address (`ldsflda`).
    Static(u32),
    /// Argument 0: `this` in an instance method.
    First,
    /// A type of another assembly (`typeof(string)`), or its module: a token of that module is no
    /// method of this one.
    Foreign,
}

/// What the walk knows: the static fields holding a constant, and the fields of a struct held in
/// a static field (static field, instance field) holding one.
pub struct Known<'k> {
    pub constants: &'k HashMap<u32, Const>,
    pub fields: &'k HashMap<(u32, u32), Const>,
}

/// The index of a short-form opcode (`ldarg.2`, `ldc.i4.7`); `ldc.i4.m1` is -1.
pub fn short_value(name: &str) -> Option<i64> {
    if name == "ldc.i4.m1" {
        return Some(-1);
    }
    name.rsplit('.').next()?.parse().ok()
}

/// The constant an `ldc` instruction pushes.
pub fn ldc(instruction: &Instruction) -> Option<Const> {
    let name = instruction.name;
    if !name.starts_with("ldc.i") {
        return None;
    }
    match instruction.operand {
        Operand::Int(value) if name == "ldc.i8" => Some(Const::I64(value)),
        Operand::Int(value) => i32::try_from(value).ok().map(Const::I32),
        Operand::None => short_value(name).and_then(|v| i32::try_from(v).ok()).map(Const::I32),
        _ => None,
    }
}

/// Walk `code`, calling `visit` with each instruction and the stack before it runs; `known`
/// gives the static fields and struct fields known to hold a constant.
pub fn walk(assembly: &Assembly, code: &[Instruction], known: &Known, mut visit: impl FnMut(&Instruction, &[Sym])) {
    let mut targets = std::collections::HashSet::new();
    for instruction in code {
        match &instruction.operand {
            Operand::Target(target) => {
                targets.insert(*target);
            }
            Operand::Targets(list) => targets.extend(list.iter().copied()),
            _ => {}
        }
    }
    let mut stack: Vec<Sym> = Vec::new();
    for instruction in code {
        if targets.contains(&instruction.offset) {
            stack.clear();
        }
        visit(instruction, &stack);
        step(assembly, instruction, known, &mut stack);
    }
}

fn pop(stack: &mut Vec<Sym>) -> Sym {
    stack.pop().unwrap_or(Sym::Unknown)
}

/// The method a reflection call returns when it binds one by a constant token: the method
/// `Module.ResolveMethod(token)` names, and the delegate `Delegate.CreateDelegate` makes from it
/// (#515). `args` are popped, so the last parameter comes first.
fn reflected(assembly: &Assembly, token: u32, this: Sym, args: &[Sym]) -> Sym {
    let name = assembly.method_name(token);
    if this == Sym::Foreign {
        let keeps = ["::get_Module", "::get_Assembly", "::get_ManifestModule"];
        return if keeps.iter().any(|end| name.ends_with(end)) { Sym::Foreign } else { Sym::Unknown };
    }
    match (name.as_str(), args) {
        ("System.Type::GetTypeFromHandle", [Sym::Foreign]) => Sym::Foreign,
        ("System.Reflection.Module::ResolveMethod", [Sym::Const(Const::I32(method))]) => {
            let method = method.cast_unsigned();
            if assembly.method(method).is_some() { Sym::Method(method) } else { Sym::Unknown }
        }
        ("System.Delegate::CreateDelegate", [Sym::Method(method), ..]) => Sym::Method(*method),
        _ => Sym::Unknown,
    }
}

fn step(assembly: &Assembly, instruction: &Instruction, known: &Known, stack: &mut Vec<Sym>) {
    let name = instruction.name;
    if let Some(value) = ldc(instruction) {
        stack.push(Sym::Const(value));
        return;
    }
    if let Some(count) = fold::arity(name) {
        let start = stack.len().saturating_sub(count);
        let operands: Option<Vec<Const>> =
            stack[start..].iter().map(|sym| if let Sym::Const(value) = sym { Some(*value) } else { None }).collect();
        let folded = operands.filter(|o| o.len() == count).and_then(|operands| fold::apply(name, &operands));
        stack.truncate(start);
        stack.push(folded.map_or(Sym::Unknown, Sym::Const));
        return;
    }
    let token = if let Operand::Token(token) = instruction.operand { token } else { 0 };
    match name {
        "nop" => {}
        "dup" => {
            let top = pop(stack);
            stack.extend([top, top]);
        }
        "pop" | "starg" | "starg.s" | "stloc" | "stloc.s" | "stsfld" => {
            pop(stack);
        }
        _ if name.starts_with("stloc.") => {
            pop(stack);
        }
        "ldarg.0" => stack.push(Sym::First),
        _ if name.starts_with("ldarg") || name.starts_with("ldloc") => stack.push(Sym::Unknown),
        "ldtoken" if crate::dotnet::foreign::defined_in(assembly, token).is_some() => stack.push(Sym::Foreign),
        "ldnull" | "ldstr" | "ldtoken" => stack.push(Sym::Unknown),
        "ldsflda" => stack.push(Sym::Static(token)),
        "ldsfld" => stack.push(known.constants.get(&token).map_or(Sym::Static(token), |value| Sym::Const(*value))),
        "ldfld" => {
            let value = match pop(stack) {
                Sym::Static(owner) => {
                    known.fields.get(&(owner, token)).map_or(Sym::Unknown, |value| Sym::Const(*value))
                }
                _ => Sym::Unknown,
            };
            stack.push(value);
        }
        "stfld" => {
            pop(stack);
            pop(stack);
        }
        "ldftn" => stack.push(Sym::Method(token)),
        "call" | "callvirt" | "newobj" => {
            let sig = assembly.method_sig(token).unwrap_or_default();
            let args: Vec<Sym> = (0..sig.params.len()).map(|_| pop(stack)).collect();
            if name == "newobj" {
                // A delegate's constructor takes the target object and the method pointer.
                let delegate = match args.as_slice() {
                    [Sym::Method(method), _] => Sym::Method(*method),
                    _ => Sym::Unknown,
                };
                stack.push(delegate);
                return;
            }
            let this = if sig.has_this { pop(stack) } else { Sym::Unknown };
            if sig.ret != "void" {
                stack.push(reflected(assembly, token, this, &args));
            }
        }
        // A cast keeps the value: `(MethodInfo)module.ResolveMethod(token)` (#515).
        "castclass" => {}
        _ => stack.clear(),
    }
}
