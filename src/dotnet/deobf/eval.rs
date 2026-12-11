/*
 * XRef — a small IL evaluator for string decryptors, inside xref and under a budget (#371)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! The evaluator runs a static method on constant arguments the way the CLR would, for the
//! instructions a decryptor uses: integer arithmetic, locals, arguments, branches, arrays, static
//! fields a static constructor sets and calls to other static methods of the assembly. It stops
//! (and the call stays as it is) at anything else, after a million steps, or once its arrays and
//! strings pass four million elements. Starting with v0.13.1 it also runs a run-time initializer
//! that builds a delegate map: objects of the assembly's own types with instance fields and
//! methods, static fields that start zeroed, and the streams, readers and dictionaries of
//! `objects`, until the initializer stores its dictionary into a static field.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use super::Analysis;
use super::fold::Const;
use super::objects::Stream;
use super::runtime::{Array, Value};
use super::values::Kind;
use crate::dotnet::signature::MethodSig;
use crate::dotnet::tables::{FIELD, METHOD_SPEC, row_of, table_of};

/// The most instructions one evaluation runs.
pub(super) const STEPS: u64 = 1_000_000;
/// The most instructions the run of a run-time initializer takes: it decrypts a resource that maps
/// every delegate field of the assembly, once per assembly.
pub(super) const INITIALIZER_STEPS: u64 = 400_000_000;
/// The most array elements and string characters one evaluation makes.
pub(super) const ALLOCATION: usize = 4 << 20;
/// The most array elements and string characters a run-time initializer allocates: it reads its
/// own resources and file, and runs an obfuscator's virtual machine over them.
pub(super) const INITIALIZER_ALLOCATION: usize = 64 << 20;
/// The deepest call nesting.
pub(super) const DEPTH: usize = 32;

#[allow(clippy::struct_excessive_bools)] // Independent switches of one run, not a state.
pub struct Machine<'a, 'b> {
    pub(super) analysis: &'b Analysis<'a>,
    pub(super) steps: u64,
    pub(super) allocated: usize,
    pub(super) depth: usize,
    pub(super) arrays: Vec<Array>,
    pub(super) statics: HashMap<u32, Value>,
    /// The static constructors already run.
    pub(super) ran: HashSet<u32>,
    /// The objects of the assembly's own types: the `TypeDef` row of each, and its instance fields.
    pub(super) objects: Vec<(u32, HashMap<u32, Value>)>,
    /// How each type's instances are kept, the bytes of each explicit struct, and the field
    /// layouts of explicit structs.
    pub(super) kinds: HashMap<u32, Kind>,
    pub(super) unions: HashMap<usize, Vec<u8>>,
    pub(super) layouts: HashMap<u32, Vec<(u32, usize, usize, bool)>>,
    pub(super) struct_names: HashMap<String, Option<u32>>,
    /// Whether a `Dictionary` stored into a static field ends the run (the delegate map).
    pub(super) capture_map: bool,
    pub(super) streams: Vec<Stream>,
    pub(super) dictionaries: Vec<Vec<(i32, i32)>>,
    pub(super) lists: Vec<Vec<Value>>,
    /// The entries of each `Hashtable` a resolver caches its assemblies in.
    pub(super) hashtables: Vec<Vec<(Value, Value)>>,
    /// What each enumerator walks and where it is (-1 before the first `MoveNext`).
    pub(super) enumerators: Vec<(Value, isize)>,
    pub(super) crypto: Vec<super::crypto::Crypto>,
    /// Whether this runs a run-time initializer: it makes objects of the assembly's types, calls
    /// their instance methods, and reads and stores any static field, which starts zeroed.
    pub(super) free: bool,
    /// The dictionary the initializer stored into a static field, where the run stopped.
    pub(super) captured: Option<usize>,
    /// What a run of an `AssemblyResolve` handler reached (#412), while one runs.
    pub(super) resolving: Option<super::resolve::Capture>,
    /// The `ResourceResolve` handler an object registered, the containers it loaded, and whether
    /// it runs now (#412).
    pub(super) resource_handler: Option<Value>,
    pub(super) containers: Vec<super::container::Container>,
    pub(super) serving: bool,
    /// The loaded image a module initializer writes method bodies into (#413), while one runs.
    pub(super) memory: Option<Box<super::bodies::Memory>>,
    /// Signatures, names and local types already read, by token or row, and the answers of
    /// dispatch and type tests already given: the hot paths of a long run.
    pub(super) sigs: HashMap<u32, Option<Rc<MethodSig>>>,
    pub(super) names: HashMap<u32, Rc<str>>,
    pub(super) locals: HashMap<u32, Rc<Vec<String>>>,
    pub(super) dispatched: HashMap<(u32, u32), u32>,
    pub(super) instances: HashMap<(u32, u32), bool>,
    pub(super) struct_fields: HashMap<u32, Option<u32>>,
    /// The types whose static constructor ran or needs none.
    pub(super) initialized: HashSet<u32>,
    /// The instruction the run reached last: method row, IL offset, opcode and token. After a
    /// run that gave up, the innermost one it could not evaluate.
    pub(super) last: (u32, u32, &'static str, u32),
    /// The most instructions this run takes: `STEPS`, or `INITIALIZER_STEPS` for a run-time pass.
    pub(super) budget: u64,
    /// Elements a run that decrypts a large container may allocate beyond the budget.
    pub(super) extra_allocation: usize,
    /// Whether a library call no model answers returns its type's default instead of stopping the
    /// run: for a protector's runtime, whose JIT hook set-up the evaluator need not follow.
    pub(super) lenient: bool,
    /// Library calls returning nothing that a module initializer's run passed over (#413).
    pub(super) skipped: Vec<String>,
}

impl<'a, 'b> Machine<'a, 'b> {
    pub fn new(analysis: &'b Analysis<'a>) -> Self {
        Self {
            analysis,
            steps: 0,
            allocated: 0,
            depth: 0,
            arrays: Vec::new(),
            statics: HashMap::new(),
            ran: HashSet::new(),
            objects: Vec::new(),
            kinds: HashMap::new(),
            unions: HashMap::new(),
            layouts: HashMap::new(),
            struct_names: HashMap::new(),
            capture_map: false,
            sigs: HashMap::new(),
            names: HashMap::new(),
            locals: HashMap::new(),
            dispatched: HashMap::new(),
            instances: HashMap::new(),
            struct_fields: HashMap::new(),
            initialized: HashSet::new(),
            streams: Vec::new(),
            dictionaries: Vec::new(),
            lists: Vec::new(),
            hashtables: Vec::new(),
            enumerators: Vec::new(),
            crypto: Vec::new(),
            last: (0, 0, "", 0),
            budget: STEPS,
            extra_allocation: 0,
            lenient: false,
            skipped: Vec::new(),
            free: false,
            captured: None,
            resolving: None,
            resource_handler: None,
            containers: Vec::new(),
            serving: false,
            memory: None,
        }
    }

    /// Run the initializer `token` with the type handle `handle` until it stores a
    /// `Dictionary<int, int>` into a static field; that dictionary's entries.
    pub fn initializer_map(mut self, token: u32, handle: u32) -> Option<Vec<(i32, i32)>> {
        self.free = true;
        self.budget = INITIALIZER_STEPS;
        self.capture_map = true;
        // The run never returns normally: it stops at the store or at what it does not model.
        let _ = self.invoke(token, vec![Value::Handle(handle)]);
        self.dictionaries.get(self.captured?).cloned()
    }

    /// A machine for the run-time pass: objects, reflection and an obfuscator's virtual machine,
    /// under the run-time budgets, keeping its heap from one call to the next.
    pub fn runtime(analysis: &'b Analysis<'a>) -> Self {
        let mut machine = Self::new(analysis);
        machine.free = true;
        machine.budget = INITIALIZER_STEPS;
        machine
    }

    /// A machine that makes objects of the assembly's types as the run-time pass does, under the
    /// step budget of one evaluation: for a static constructor whose object a key reads (#414).
    pub fn objects(analysis: &'b Analysis<'a>) -> Self {
        let mut machine = Self::new(analysis);
        machine.free = true;
        machine
    }

    /// Run the static constructor of the `TypeDef` row `row`, once.
    pub fn run_initializer(&mut self, row: u32) {
        self.steps = 0;
        self.initialize_type(row);
    }

    /// The integer fields of the objects that static fields hold, by (static field, field): what
    /// a module initializer left for the code to read its keys from.
    pub fn object_keys(&self) -> HashMap<(u32, u32), Const> {
        let mut keys = HashMap::new();
        let held: Vec<(u32, usize)> = self
            .statics
            .iter()
            .filter_map(|(&field, value)| if let Value::Object(object) = value { Some((field, *object)) } else { None })
            .collect();
        for (field, object) in held {
            let Some((_, fields)) = self.objects.get(object) else { continue };
            for (&inner, value) in fields {
                if let Some(constant) = value.int() {
                    keys.insert((field, inner), constant);
                }
            }
        }
        keys
    }

    /// The string the static method `token` returns for `args`, on this machine: what earlier
    /// calls built (a decrypted table, keys) is kept. Each call has the run-time step budget.
    pub fn decrypt_kept(&mut self, token: u32, args: &[Const]) -> Option<String> {
        self.steps = 0;
        match self.invoke(token, args.iter().map(|&value| Value::Int(value)).collect())? {
            Value::Str(text) => Some(text),
            _ => None,
        }
    }

    /// The string the static method `token` returns for `args`.
    pub fn decrypt(mut self, token: u32, args: &[Const]) -> Option<String> {
        match self.invoke(token, args.iter().map(|&value| Value::Int(value)).collect())? {
            Value::Str(text) => Some(text),
            _ => None,
        }
    }

    /// Count `count` new elements against the allocation budget.
    pub(super) fn allocate(&mut self, count: usize) -> Option<()> {
        let budget = if self.free { INITIALIZER_ALLOCATION } else { ALLOCATION } + self.extra_allocation;
        self.allocated = self.allocated.checked_add(count).filter(|&total| total <= budget)?;
        Some(())
    }

    /// Run the method `token` of this assembly; `None` when the evaluation stops.
    pub(super) fn invoke(&mut self, token: u32, args: Vec<Value>) -> Option<Value> {
        if self.depth >= DEPTH {
            return None;
        }
        self.depth += 1;
        let result = self.run(row_of(token), args);
        self.depth -= 1;
        result
    }

    /// The value of static field `field`: a known constant, or what its static constructor stores.
    pub(super) fn load_static(&mut self, field: u32) -> Option<Value> {
        if let Some(value) = self.analysis.constants.get(&field) {
            return Some(Value::Int(*value));
        }
        if let Some(value) = self.statics.get(&field) {
            return Some(value.clone());
        }
        if let Some(home) = self.analysis.home(field) {
            if self.ran.insert(home) {
                // A static constructor that stops part-way still leaves the fields it stored.
                let _ = self.invoke((0x06 << 24) | home, Vec::new());
            }
            if let Some(value) = self.statics.get(&field) {
                return Some(value.clone());
            }
        }
        if self.free {
            // The CLR runs a type's static constructor before the first access to its fields.
            let owner = (table_of(field) == FIELD)
                .then(|| self.analysis.assembly.fields.get(row_of(field).wrapping_sub(1) as usize).map(|f| f.owner))
                .flatten();
            if let Some(owner) = owner {
                self.initialize_type(owner);
                if let Some(value) = self.statics.get(&field) {
                    return Some(value.clone());
                }
            }
        }
        if self.free
            && let Some(&target) = self.analysis.delegates.get(&field)
        {
            // A delegate field the static constructors or the run-time map bind to a method.
            return Some(Value::Method(target));
        }
        if self.free { self.zero(field) } else { None }
    }

    /// Run the static constructor of the `TypeDef` row `row` once, as the CLR does before the
    /// type is first used. One that stops part-way leaves the fields it stored.
    pub(super) fn initialize_type(&mut self, row: u32) {
        if !self.initialized.insert(row) {
            return;
        }
        let assembly = self.analysis.assembly;
        let Some(ty) = assembly.type_def(row) else { return };
        // A type whose static fields are all delegates the map binds needs no constructor: the
        // fields read as their methods already.
        if !ty.fields.is_empty()
            && ty
                .fields
                .clone()
                .all(|field| self.analysis.delegates.contains_key(&((u32::try_from(FIELD).unwrap_or(4) << 24) | field)))
        {
            return;
        }
        let Some(cctor) =
            ty.methods.clone().find(|&m| assembly.methods.get(m as usize - 1).is_some_and(|d| d.name == ".cctor"))
        else {
            return;
        };
        if self.ran.insert(cctor) {
            let _ = self.invoke((0x06 << 24) | cctor, Vec::new());
        }
    }

    /// The method a `MethodSpec` instantiates; any other token as it is. Type arguments are
    /// erased: the evaluator's values carry their own kinds.
    pub(super) fn generic_target(&self, token: u32) -> u32 {
        if table_of(token) == METHOD_SPEC {
            self.analysis.assembly.md.tables.coded(METHOD_SPEC, row_of(token), 0)
        } else {
            token
        }
    }

    /// The signature of the method `token`, read once.
    pub(super) fn sig(&mut self, token: u32) -> Option<Rc<MethodSig>> {
        if let Some(sig) = self.sigs.get(&token) {
            return sig.clone();
        }
        let sig = self.analysis.assembly.method_sig(token).map(Rc::new);
        self.sigs.insert(token, sig.clone());
        sig
    }

    /// `Type::Method` for the method `token`, formatted once.
    pub(super) fn name(&mut self, token: u32) -> Rc<str> {
        if let Some(name) = self.names.get(&token) {
            return name.clone();
        }
        let name: Rc<str> = self.analysis.assembly.method_name(token).into();
        self.names.insert(token, name.clone());
        name
    }

    /// The types of the locals of the method in `MethodDef` row `row`, read once.
    pub(super) fn local_types(&mut self, row: u32) -> Option<Rc<Vec<String>>> {
        if let Some(types) = self.locals.get(&row) {
            return Some(types.clone());
        }
        let method = self.analysis.assembly.methods.get(row.checked_sub(1)? as usize)?;
        let types = Rc::new(self.analysis.assembly.locals(method));
        self.locals.insert(row, types.clone());
        Some(types)
    }

    /// A call, `callvirt` or `newobj` of `token` with `args` (the receiver first): a library
    /// call, a method of the assembly, or `None` where the evaluation stops.
    pub(super) fn call(&mut self, name: &str, token: u32, mut args: Vec<Value>, constructor: bool) -> Option<Value> {
        let assembly = self.analysis.assembly;
        let token = self.own_member(self.generic_target(token));
        let sig = self.sig(token)?;
        let own_body = assembly.method(token).is_some_and(|method| method.body.is_some());
        // The library's models and the delegate and base-constructor cases apply to methods
        // without a body in this assembly; one with a body runs.
        let method_name = if own_body { Rc::from("") } else { self.name(token) };
        if !own_body
            && self.free
            && method_name.ends_with("::Invoke")
            && !method_name.starts_with("System.Reflection.")
            && let Some((delegate @ (Value::Method(_) | Value::Delegate(..)), rest)) = args.split_first()
        {
            // A delegate bound to a method: the call goes to that method.
            return self.call_delegate(&delegate.clone(), rest.to_vec());
        }
        if !own_body
            && self.free
            && name == "newobj"
            && let [target, Value::Method(method)] = args.as_slice()
            && method_name.ends_with("::.ctor")
        {
            // `new D(target, &method)`: a delegate, bound to its target unless that is null.
            return Some(Value::Delegate(Box::new(target.clone()), *method));
        }
        if !own_body
            && self.free
            && matches!(args.first(), Some(Value::FieldAddr(..) | Value::StaticAddr(_) | Value::ElemAddr(..)))
            && method_name.split_once("::").is_some_and(|(owner, _)| super::clr::PRIMITIVE_OWNERS.contains(&owner))
        {
            // A method of a primitive called on its address: on the value there.
            let receiver = args[0].clone();
            args[0] = self.deref(&receiver)?;
        }
        if !own_body
            && self.free
            && name == "call"
            && method_name.ends_with("::.ctor")
            && assembly.method(token).is_none()
            && matches!(args.first(), Some(Value::Object(_)))
        {
            // A library base class's constructor run on an object of the assembly: it sets only
            // the library's own fields, which the evaluator does not read.
            return Some(Value::Null);
        }
        if !own_body && let Some(result) = self.library(&method_name, &args) {
            return Some(result);
        }
        // A resolver run ends where the handler loads its assembly: that is not a call to answer.
        if self.resolving.as_ref().is_some_and(|capture| capture.loaded.is_some()) {
            return None;
        }
        if !own_body && self.lenient {
            // A library call answers its default; a P/Invoke of the assembly (no body) succeeds:
            // a non-zero number or a fake pointer, as `VirtualProtect` or `GetModuleHandle` would.
            if assembly.method(token).is_none() {
                return Some(default_of(&sig.ret));
            }
            return match sig.ret.as_str() {
                "nint" | "nuint" | "System.IntPtr" | "System.UIntPtr" => self.native_pointer(),
                "void" => Some(Value::Null),
                ret => Some(match default_of(ret) {
                    Value::Int(Const::I64(_)) => Value::Int(Const::I64(1)),
                    Value::Int(_) => Value::Int(Const::I32(1)),
                    other => other,
                }),
            };
        }
        let token = if name == "callvirt" { self.dispatch(token, args.first()) } else { token };
        let own = assembly.method(token).filter(|method| method.body.is_some());
        if self.free
            && let Some(owner) = assembly.method(token).map(|method| method.owner)
            && (!sig.has_this || name == "newobj")
        {
            self.initialize_type(owner);
        }
        if self.free && name == "newobj" && own.is_some() {
            self.allocate(1)?;
            let row = own?.owner;
            let object = if self.kind(row) == Kind::Class {
                self.objects.push((row, HashMap::new()));
                Value::Object(self.objects.len() - 1)
            } else {
                self.new_struct(row)?
            };
            let mut with_this = vec![object.clone()];
            with_this.extend(args);
            self.invoke(token, with_this)?;
            return Some(object);
        }
        if constructor && name == "newobj" {
            // An object a static constructor makes that no decryptor reads.
            return Some(Value::Opaque);
        }
        if self.free && sig.has_this && name != "newobj" && own.is_some() {
            return self.invoke(token, args);
        }
        if !sig.has_this && name == "call" && own.is_some_and(|m| m.name != ".cctor") {
            return self.invoke(token, args);
        }
        None
    }
}

/// The default value of a return type a signature names: zero for a number, null otherwise.
fn default_of(ty: &str) -> Value {
    match ty {
        "bool" | "byte" | "sbyte" | "char" | "short" | "ushort" | "int" | "uint" => Value::Int(Const::I32(0)),
        "long" | "ulong" | "nint" | "nuint" | "System.IntPtr" | "System.UIntPtr" => Value::Int(Const::I64(0)),
        _ => Value::Null,
    }
}
