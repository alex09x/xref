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

mod bcl;
pub mod bodies;
mod cipher;
mod clr;
mod container;
mod crypto;
mod dispatch;
pub mod effects;
pub mod embedded;
mod eval;
mod exec;
mod fast;
pub mod fold;
mod hashtable;
mod hooked;
mod host;
mod loader;
mod lower;
mod memory;
mod native;
mod objects;
mod operator;
mod pinned;
mod proxy;
mod reflect;
pub mod rename;
pub mod report;
mod resolve;
mod runtime;
mod saved;
mod session;
mod statics;
mod structs;
pub mod tokens;
mod values;
mod walk;

use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};

use rayon::prelude::*;

use fold::Const;
use walk::{Known, Sym, walk};

use super::assembly::{Assembly, MethodDef};
use super::il::{Instruction, Operand};
use super::tables::{MEMBER_REF, METHOD_DEF, row_of, table_of};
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
    /// Each method as the evaluator runs it, read on its first run (#439).
    lowered: lower::Methods,
    /// The member of this assembly each `MemberRef` names, read on first use.
    owned: tokens::Owned,
    /// The rows of the methods storing each static field, once per `stsfld`.
    stores: HashMap<u32, Vec<u32>>,
    /// The static fields whose address some code takes.
    address_taken: HashSet<u32>,
    /// The static fields holding one constant.
    pub constants: HashMap<u32, Const>,
    /// The static fields whose static constructor the evaluator could not finish, with the
    /// reason: a string key reading one does not fold (#414).
    unresolved: statics::Unresolved,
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
    /// The methods that only pass their arguments on to another method of the assembly. Clean
    /// code has them too (`static void Go() => Run();`), so they are followed as stubs only in an
    /// assembly that shows a sign only an obfuscator leaves.
    pub direct: HashSet<u32>,
    /// Read once: whether the assembly shows a sign only an obfuscator leaves, and whether few
    /// user strings serve many methods.
    strong: bool,
    few: bool,
    /// Read once: whether the user strings are so few that they look encrypted.
    scarce: bool,
    /// The delegate field each call of such a stub passes, by caller row and call offset.
    sites: HashMap<(u32, u32), u32>,
    cache: Mutex<Decryptions>,
    decrypted: OnceLock<Vec<Decrypted>>,
    /// What the run-time pass found, run on first use.
    runtime: OnceLock<session::Runtime>,
    /// The assembly's own enum types with their members, read on first use (#400).
    enums: OnceLock<HashMap<String, crate::dotnet::enums::Members>>,
    /// What each method does, by row - 1, once read (#447).
    effects: Vec<OnceLock<effects::Effect>>,
    /// The fields stored outside constructors, read on first use (#447).
    changed: OnceLock<HashSet<u32>>,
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
            lowered: code.iter().map(|_| OnceLock::new()).collect(),
            effects: code.iter().map(|_| OnceLock::new()).collect(),
            changed: OnceLock::new(),
            owned: (0..assembly.md.tables.rows[MEMBER_REF]).map(|_| OnceLock::new()).collect(),
            code,
            stores,
            address_taken,
            constants: HashMap::new(),
            unresolved: HashMap::new(),
            delegates: HashMap::new(),
            stubs: HashMap::new(),
            fields: HashMap::new(),
            mapped: 0,
            dynamic: HashSet::new(),
            direct: HashSet::new(),
            strong: false,
            few: false,
            scarce: false,
            sites: HashMap::new(),
            cache: Mutex::new(HashMap::new()),
            decrypted: OnceLock::new(),
            runtime: OnceLock::new(),
            enums: OnceLock::new(),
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
        let through_fields =
            analysis.stubs.keys().filter(|stub| !analysis.direct.contains(stub)).count() + analysis.dynamic.len();
        analysis.strong = through_fields >= 3
            || analysis.mapped > 0
            || report::guid_fields(assembly) > 0
            || !analysis.module_types().is_empty();
        let methods = assembly.bodies.len();
        let strings = assembly.md.heaps.user_string_entries().len();
        analysis.few = methods >= 16 && strings * 4 < methods;
        // Strings an obfuscator encrypted leave a handful for many methods; a large clean
        // assembly may have one for every four.
        analysis.scarce = methods >= 16 && strings * 20 < methods;
        if !analysis.strong {
            let direct = &analysis.direct;
            analysis.stubs.retain(|stub, _| !direct.contains(stub));
        }
        if analysis.decrypts() {
            // Keys over static fields a static constructor computes (#414).
            let statics = statics::evaluate(&analysis);
            analysis.constants.extend(statics.constants);
            analysis.unresolved = statics.unresolved;
            // `Holder.Instance.Field` over an object a static constructor makes (#414).
            for (key, value) in statics.fields {
                analysis.fields.entry(key).or_insert(value);
            }
        }
        analysis
    }

    /// Whether the assembly shows a sign only an obfuscator leaves: stubs over delegate fields, a
    /// delegate map built at run time, GUID-named `<Module>` fields or `<Module>{GUID}` types. Few
    /// user strings, many delegate types and methods that only call another occur in clean code.
    pub const fn obfuscated(&self) -> bool {
        self.strong
    }

    /// The members of the enum type `name` (a full name): one the assembly defines, or a common
    /// library enum.
    pub fn enum_members(&self, name: &str) -> Option<crate::dotnet::enums::Members> {
        let own = self.enums.get_or_init(|| crate::dotnet::enums::own(self.assembly));
        own.get(name).cloned().or_else(|| crate::dotnet::enums::library(name))
    }

    /// Whether few user strings serve many methods, as when an obfuscator encrypts them.
    pub const fn few_strings(&self) -> bool {
        self.few
    }

    /// Whether decryptor calls are evaluated: in an obfuscated assembly, or one with so few user
    /// strings for its methods that they look encrypted. A clean assembly keeps its calls of
    /// `string Name(int id)` as calls.
    pub const fn decrypts(&self) -> bool {
        self.strong || self.scarce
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
                    Sym::Unknown | Sym::Static(_) | Sym::First => {}
                }
            }
        }
    }

    /// The static methods whose body loads its arguments, perhaps a delegate field, calls the
    /// delegate's `Invoke` or a method directly, and returns.
    fn read_stubs(&mut self) {
        let stubs: HashMap<u32, u32> =
            self.assembly.methods.iter().filter_map(|method| Some((method.token, self.stub_target(method)?))).collect();
        self.direct = stubs
            .keys()
            .copied()
            .filter(|&stub| self.code(row_of(stub)).iter().find(|i| i.name != "nop").is_none_or(|i| i.name != "ldsfld"))
            .collect();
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

    /// The text the decryptor `token` returns for `args`: what the run-time pass decrypted, or what
    /// the bounded evaluator gets to on its own.
    pub fn decrypt(&self, token: u32, args: &[Const]) -> Option<String> {
        if !self.decrypts() {
            return None;
        }
        if let Some(text) = self.runtime().texts.get(&(token, args.to_vec())) {
            return text.clone();
        }
        self.decrypt_bounded(token, args)
    }

    /// The text the decryptor `token` returns for `args` from the bounded evaluator alone.
    fn decrypt_bounded(&self, token: u32, args: &[Const]) -> Option<String> {
        if !self.decryptor(token) {
            return None;
        }
        let key = (token, args.to_vec());
        if let Some(known) = self.cache.lock().ok().and_then(|cache| cache.get(&key).cloned()) {
            return known;
        }
        let text = eval::Machine::new(self).decrypt(token, args);
        if let Ok(mut cache) = self.cache.lock() {
            cache.insert(key, text.clone());
        }
        text
    }

    /// Every decryptor call with constant arguments in the assembly, with its text.
    pub fn decrypted(&self) -> &[Decrypted] {
        self.decrypted.get_or_init(|| {
            let mut found = Vec::new();
            if !self.decrypts() {
                return found;
            }
            for call in self.decryptor_calls(self.known_fields()) {
                let Some(args) = call.args else { continue };
                if let Some(text) = self.decrypt(call.callee, &args) {
                    found.push(Decrypted { method: call.method, offset: call.offset, callee: call.callee, args, text });
                }
            }
            found
        })
    }
}
