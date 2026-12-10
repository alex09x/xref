/*
 * XRef — undoing what .NET obfuscators do: folded constants, proxy calls and decrypted strings (#371)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Commercial .NET obfuscators hide meaning with three generic transformations. Constants become
//! arithmetic over literals and over static fields a static constructor sets once; calls go
//! through stubs that invoke delegate fields made from the real methods; strings become calls to a
//! decryptor with a number. The analysis here reads the whole assembly once: the static fields
//! holding one constant, the delegate fields and the stubs. A small IL evaluator inside xref (never
//! the CLR: nothing is loaded or run outside xref) evaluates a decryptor call with constant
//! arguments under a step and an allocation budget. Starting with v0.13.1 the same evaluator
//! recovers a delegate map that a run-time initializer decrypts from a manifest resource
//! (`loader`), stubs that take their delegate as the last argument resolve per call site
//! (`proxy`), and fields of a struct a static constructor fills read as constants (`structs`).

// Metadata rows and indexes are at most 24 bits: the casts below keep them.
#![allow(clippy::cast_possible_truncation)]

mod eval;
pub mod fold;
mod loader;
mod objects;
mod proxy;
pub mod report;
mod runtime;
mod structs;
mod walk;

use std::cell::{OnceCell, RefCell};
use std::collections::{HashMap, HashSet};

use rayon::prelude::*;

use fold::Const;
use walk::{Known, Sym, walk};

use super::assembly::{Assembly, MethodDef};
use super::il::{Instruction, Operand};
use super::tables::{METHOD_DEF, row_of, table_of};
use super::xrefs::instructions;
use crate::image::Image;

/// A decryptor call whose arguments are constants, with the text it returns.
pub struct Decrypted {
    /// The row of the calling method.
    pub method: u32,
    pub offset: u32,
    pub callee: u32,
    pub args: Vec<Const>,
    pub text: String,
}

/// What the assembly's obfuscation hides, read once from all of its code.
pub struct Analysis<'a> {
    pub image: &'a Image,
    pub assembly: &'a Assembly,
    /// The instructions of each method, by row - 1.
    code: Vec<Vec<Instruction>>,
    /// The rows of the methods storing each static field, once per `stsfld`.
    stores: HashMap<u32, Vec<u32>>,
    /// The static fields whose address some code takes.
    address_taken: HashSet<u32>,
    /// The static fields holding one constant.
    pub constants: HashMap<u32, Const>,
    /// The delegate fields made from one method: field token to method token.
    pub delegates: HashMap<u32, u32>,
    /// The stubs: method token to the method it forwards to. A stub calling its target directly
    /// counts only when the target is a method of this assembly, so a wrapper of a library call
    /// is not one.
    pub stubs: HashMap<u32, u32>,
    /// The struct fields of static fields holding one constant: (static field, field) to it.
    pub fields: HashMap<(u32, u32), Const>,
    /// How many delegate fields a run-time initializer maps from a resource.
    pub mapped: usize,
    /// The stubs taking the delegate they invoke as their last argument.
    dynamic: HashSet<u32>,
    /// The delegate field each call of such a stub passes, by caller row and call offset.
    sites: HashMap<(u32, u32), u32>,
    cache: RefCell<Decryptions>,
    decrypted: OnceCell<Vec<Decrypted>>,
}

/// The texts decryptor calls returned, by method and arguments; `None` where the evaluation stopped.
type Decryptions = HashMap<(u32, Vec<Const>), Option<String>>;

/// The longest chain of stubs followed.
const CHAIN: usize = 8;

impl<'a> Analysis<'a> {
    pub fn new(image: &'a Image, assembly: &'a Assembly) -> Self {
        let code: Vec<Vec<Instruction>> =
            assembly.methods.par_iter().map(|method| instructions(image, method)).collect();
        let mut stores: HashMap<u32, Vec<u32>> = HashMap::new();
        let mut address_taken = HashSet::new();
        for (index, instructions) in code.iter().enumerate() {
            for instruction in instructions {
                match (instruction.name, &instruction.operand) {
                    ("stsfld", Operand::Token(token)) => stores.entry(*token).or_default().push(index as u32 + 1),
                    ("ldsflda", Operand::Token(token)) => {
                        address_taken.insert(*token);
                    }
                    _ => {}
                }
            }
        }
        let mut analysis = Self {
            image,
            assembly,
            code,
            stores,
            address_taken,
            constants: HashMap::new(),
            delegates: HashMap::new(),
            stubs: HashMap::new(),
            fields: HashMap::new(),
            mapped: 0,
            dynamic: HashSet::new(),
            sites: HashMap::new(),
            cache: RefCell::new(HashMap::new()),
            decrypted: OnceCell::new(),
        };
        analysis.read_constructors();
        analysis.fields = structs::struct_constants(&analysis);
        // The delegate map a run-time initializer builds, once per assembly.
        let map = loader::runtime_map(&analysis);
        analysis.mapped = map.len();
        for (field, method) in map {
            analysis.delegates.entry(field).or_insert(method);
        }
        analysis.read_stubs();
        analysis.read_delegate_stubs();
        analysis
    }

    /// The instructions of `MethodDef` row `row`.
    fn code(&self, row: u32) -> &[Instruction] {
        self.code.get(row.wrapping_sub(1) as usize).map_or(&[], Vec::as_slice)
    }

    /// Whether `MethodDef` row `row` is a static constructor that may set a static field of
    /// `TypeDef` row `owner`: the type's own or the module initializer (the `<Module>` type's).
    fn initializes(&self, row: u32, owner: u32) -> bool {
        let Some(method) = self.assembly.methods.get(row.wrapping_sub(1) as usize) else { return false };
        let module = self.assembly.type_def(method.owner).is_some_and(|ty| ty.name == "<Module>");
        method.name == ".cctor" && (method.owner == owner || module)
    }

    /// The row of the static constructor that is the only code storing static field `field`.
    pub fn home(&self, field: u32) -> Option<u32> {
        let owner = self.assembly.fields.get(row_of(field).wrapping_sub(1) as usize)?.owner;
        match self.stores.get(&field)?.as_slice() {
            [row] if !self.address_taken.contains(&field) && self.initializes(*row, owner) => Some(*row),
            _ => None,
        }
    }

    /// The constants and delegates the static constructors store once.
    fn read_constructors(&mut self) {
        let (empty, no_fields) = (HashMap::new(), HashMap::new());
        let known = Known { constants: &empty, fields: &no_fields };
        for method in self.assembly.methods.iter().filter(|method| method.name == ".cctor") {
            let row = row_of(method.token);
            let mut found = Vec::new();
            walk(self.assembly, self.code(row), &known, |instruction, stack| {
                if let ("stsfld", Operand::Token(field)) = (instruction.name, &instruction.operand) {
                    found.push((*field, stack.last().copied().unwrap_or(Sym::Unknown)));
                }
            });
            for (field, value) in found {
                if self.home(field) != Some(row) {
                    continue;
                }
                match value {
                    Sym::Const(value) => {
                        self.constants.insert(field, value);
                    }
                    Sym::Method(target) => {
                        self.delegates.insert(field, target);
                    }
                    Sym::Unknown | Sym::Static(_) => {}
                }
            }
        }
    }

    /// The static methods whose body loads its arguments, perhaps a delegate field, calls the
    /// delegate's `Invoke` or a method directly, and returns.
    fn read_stubs(&mut self) {
        let stubs: HashMap<u32, u32> =
            self.assembly.methods.iter().filter_map(|method| Some((method.token, self.stub_target(method)?))).collect();
        self.stubs = stubs;
    }

    fn stub_target(&self, method: &MethodDef) -> Option<u32> {
        let sig = self.assembly.method_sig(method.token)?;
        if sig.has_this || method.flags & 0x10 == 0 || method.name.starts_with('.') {
            return None;
        }
        let code: Vec<&Instruction> = self.code(row_of(method.token)).iter().filter(|i| i.name != "nop").collect();
        let (field, rest) = match code.split_first() {
            Some((first, rest)) if first.name == "ldsfld" => (Some(first.operand.clone()), rest),
            _ => (None, code.as_slice()),
        };
        let count = sig.params.len();
        let (last, body) = rest.split_last()?;
        let (call, args) = body.split_last()?;
        if last.name != "ret" || args.len() != count {
            return None;
        }
        for (index, arg) in args.iter().enumerate() {
            let loaded = match (arg.name, &arg.operand) {
                ("ldarg.s" | "ldarg", Operand::Var(at)) => usize::from(*at),
                (name, Operand::None) if name.starts_with("ldarg.") => {
                    usize::try_from(walk::short_value(name)?).ok()?
                }
                _ => return None,
            };
            if loaded != index {
                return None;
            }
        }
        let Operand::Token(token) = call.operand else { return None };
        match field {
            Some(Operand::Token(field)) => {
                let invoke = self.assembly.method_name(token).ends_with("::Invoke");
                (matches!(call.name, "call" | "callvirt") && invoke).then(|| self.delegates.get(&field).copied())?
            }
            _ => (call.name == "call" && token != method.token && table_of(token) == METHOD_DEF).then_some(token),
        }
    }

    /// The method a call of `token` reaches through stubs, and the first stub, when it is one.
    pub fn forward(&self, token: u32) -> Option<(u32, u32)> {
        let mut target = *self.stubs.get(&token)?;
        for _ in 0..CHAIN {
            match self.stubs.get(&target) {
                Some(&next) if next != token => target = next,
                _ => break,
            }
        }
        Some((target, token))
    }

    /// Whether `token` may be a string decryptor: a static method of this assembly that takes
    /// integers and returns a string.
    pub fn decryptor(&self, token: u32) -> bool {
        let Some(sig) = self.assembly.method(token).and_then(|_| self.assembly.method_sig(token)) else {
            return false;
        };
        let integers = ["int", "uint", "long", "ulong", "short", "ushort", "byte", "sbyte", "char"];
        !sig.has_this
            && sig.ret == "string"
            && !sig.params.is_empty()
            && sig.params.iter().all(|param| integers.contains(&param.as_str()))
    }

    /// The text the decryptor `token` returns for `args`, when the evaluator gets there.
    pub fn decrypt(&self, token: u32, args: &[Const]) -> Option<String> {
        if !self.decryptor(token) {
            return None;
        }
        let key = (token, args.to_vec());
        if let Some(known) = self.cache.borrow().get(&key) {
            return known.clone();
        }
        let text = eval::Machine::new(self).decrypt(token, args);
        self.cache.borrow_mut().insert(key, text.clone());
        text
    }

    /// Every decryptor call with constant arguments in the assembly, with its text.
    pub fn decrypted(&self) -> &[Decrypted] {
        self.decrypted.get_or_init(|| {
            let mut found = Vec::new();
            let known = Known { constants: &self.constants, fields: &self.fields };
            for (index, code) in self.code.iter().enumerate() {
                let row = index as u32 + 1;
                let mut calls = Vec::new();
                walk(self.assembly, code, &known, |instruction, stack| {
                    let ("call", Operand::Token(token)) = (instruction.name, &instruction.operand) else { return };
                    if self.decryptor(*token) {
                        calls.push((instruction.offset, *token, stack.to_vec()));
                    } else if self.dynamic.contains(token)
                        && let Some((target, _)) = self.forward_at(*token, row, instruction.offset)
                        && self.decryptor(target)
                    {
                        // A decryptor reached through a stub: its arguments are all but the delegate.
                        calls.push((instruction.offset, target, stack[..stack.len().saturating_sub(1)].to_vec()));
                    }
                });
                for (offset, callee, stack) in calls {
                    let count = self.assembly.method_sig(callee).map_or(0, |sig| sig.params.len());
                    let Some(start) = stack.len().checked_sub(count) else { continue };
                    let args: Option<Vec<Const>> = stack[start..]
                        .iter()
                        .map(|sym| if let Sym::Const(value) = sym { Some(*value) } else { None })
                        .collect();
                    let Some(args) = args else { continue };
                    if let Some(text) = self.decrypt(callee, &args) {
                        found.push(Decrypted { method: index as u32 + 1, offset, callee, args, text });
                    }
                }
            }
            found
        })
    }
}
