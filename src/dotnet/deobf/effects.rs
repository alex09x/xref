/*
 * XRef — what a .NET method reads and changes, for the order of the statements `c` prints (#447)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! `c` prints a value where it is used, not where it was loaded. That reads the same only when
//! nothing between the two places changes what the value reads. The effect of a method is read
//! from its IL: the fields it loads and stores, the array elements it touches, and what the
//! methods it calls do. A virtual method, a delegate and an interface of the library may reach any
//! code of the assembly.

use std::collections::{BTreeSet, HashMap, HashSet};

use super::Analysis;
use super::fold::Const;
use super::walk::{Known, Sym, walk};
use crate::dotnet::il::{Instruction, Operand};
use crate::dotnet::tables::{FIELD, MEMBER_REF, METHOD_DEF, row_of, table_of};

/// A place a value is read from or stored to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Place {
    Arg(usize),
    Local(usize),
    /// A field, of any object, by token.
    Field(u32),
    /// Array elements and whatever a reference or a pointer points to.
    Memory,
    /// The inside of a new object only the method being printed knows, by its temporary.
    Fresh(usize),
}

/// The least known code a value or a statement runs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Calls {
    /// None, or only code whose reads and stores are listed.
    #[default]
    None,
    /// The library: it may change its own objects, not the fields of this assembly.
    Library,
    /// Any code of this assembly.
    Own,
}

/// What an expression, a statement or a method reads, changes and calls.
#[derive(Clone, Debug, Default)]
pub struct Effect {
    pub reads: BTreeSet<Place>,
    pub writes: BTreeSet<Place>,
    /// The fields a method stores through its `this`: in a new object no one else has read them.
    pub own: BTreeSet<Place>,
    pub calls: Calls,
    /// Whether a method stores its `this` or passes it on: a new object is then known elsewhere.
    pub leaks: bool,
}

impl Effect {
    /// The effect of a method called on some object: what it stores through `this` it stores there.
    fn on_an_object(mut self) -> Self {
        self.writes.append(&mut self.own);
        self
    }

    /// Library code: it touches memory it is given and its own objects.
    fn library() -> Self {
        let memory = BTreeSet::from([Place::Memory]);
        Self { reads: memory.clone(), writes: memory, calls: Calls::Library, ..Self::default() }
    }

    /// Code nothing is known about.
    fn unknown() -> Self {
        Self { calls: Calls::Own, ..Self::default() }
    }

    pub fn merge(&mut self, other: &Self) {
        self.reads.extend(&other.reads);
        self.writes.extend(&other.writes);
        self.own.extend(&other.own);
        self.calls = self.calls.max(other.calls);
        self.leaks |= other.leaks;
    }
}

/// How deep a method's callees are read; a deeper call counts as unknown code.
const DEPTH: usize = 6;

/// How many instructions one question reads; past them a call counts as unknown code.
const BUDGET: usize = 20_000;

/// The methods whose effect is being read, from the one asked for inwards.
struct Walk {
    active: Vec<u32>,
    /// The result misses what an outer method on the way does, or stopped at a limit: it holds
    /// only for this walk.
    partial: bool,
    left: usize,
}

/// Library types whose methods only compute from their arguments.
const PURE: [&str; 23] = [
    "string",
    "int",
    "uint",
    "long",
    "ulong",
    "short",
    "ushort",
    "byte",
    "sbyte",
    "char",
    "bool",
    "float",
    "double",
    "decimal",
    "System.Math",
    "System.MathF",
    "System.Convert",
    "System.BitConverter",
    "System.DateTime",
    "System.TimeSpan",
    "System.Guid",
    "System.Type",
    "System.Numerics.BitOperations",
];

impl Analysis<'_> {
    /// Whether code that runs `first` and then `second` differs from code that runs `second` first.
    pub fn ordered(&self, first: &Effect, second: &Effect) -> bool {
        let meet = |a: &BTreeSet<Place>, b: &BTreeSet<Place>| a.intersection(b).next().is_some();
        meet(&first.writes, &second.reads)
            || meet(&second.writes, &first.reads)
            || meet(&first.writes, &second.writes)
            || (first.calls != Calls::None && second.calls != Calls::None)
            || self.reaches(first.calls, second)
            || self.reaches(second.calls, first)
    }

    /// Whether unlisted code may change what `other` reads or see what it stores.
    fn reaches(&self, calls: Calls, other: &Effect) -> bool {
        let foreign = |place: &Place| match place {
            Place::Memory => true,
            Place::Field(field) => table_of(*field) != FIELD,
            Place::Arg(_) | Place::Local(_) | Place::Fresh(_) => false,
        };
        match calls {
            Calls::None => false,
            Calls::Library => other.reads.iter().chain(&other.writes).any(foreign),
            Calls::Own => {
                other.writes.iter().any(|place| matches!(place, Place::Field(_) | Place::Memory))
                    || other.reads.iter().any(|place| match place {
                        Place::Field(field) => foreign(place) || self.changed_later().contains(field),
                        _ => foreign(place),
                    })
            }
        }
    }

    /// The fields some method other than a constructor stores or takes the address of. Any other
    /// field keeps its value once its object or type is made.
    fn changed_later(&self) -> &HashSet<u32> {
        self.changed.get_or_init(|| {
            let mut changed = HashSet::new();
            for (method, code) in self.assembly.methods.iter().zip(&self.code) {
                let mut stores = |instruction: &Instruction, stack: &[Sym]| {
                    let Operand::Token(token) = instruction.operand else { return };
                    let made_here = match instruction.name {
                        // A constructor may be given another object of its type.
                        "stfld" => method.name == ".ctor" && object(stack, 1) == Sym::First,
                        "ldflda" => method.name == ".ctor" && object(stack, 0) == Sym::First,
                        "stsfld" | "ldsflda" => {
                            // Of its own type: another type's initializer may run at any time.
                            let field = self.own_member(token);
                            let owner = self.assembly.fields.get(row_of(field).wrapping_sub(1) as usize);
                            method.name == ".cctor" && owner.is_some_and(|owner| owner.owner == method.owner)
                        }
                        _ => return,
                    };
                    if !made_here {
                        changed.insert(self.own_member(token));
                    }
                };
                if method.name == ".ctor" {
                    walk(self.assembly, code, &nothing_known(&HashMap::new(), &HashMap::new()), stores);
                } else {
                    for instruction in code {
                        stores(instruction, &[]);
                    }
                }
            }
            changed
        })
    }

    /// The field a field instruction's token names: this assembly's own where it has it.
    pub fn field_place(&self, token: u32) -> Place {
        Place::Field(self.own_member(token))
    }

    /// What a call of `token` by the instruction `name` does besides computing its result.
    pub fn call_effect(&self, name: &str, token: u32) -> Effect {
        let effect = self.effect_of(name, token);
        // A constructor's `this` is the new object.
        if name == "newobj" { Effect { own: BTreeSet::new(), ..effect } } else { effect.on_an_object() }
    }

    /// What a call of `token` on a new object no other code knows does outside that object, when
    /// that is known.
    pub fn effect_outside(&self, name: &str, token: u32) -> Option<Effect> {
        let mut effect = Effect { own: BTreeSet::new(), ..self.effect_of(name, token) };
        if effect.calls == Calls::None {
            return Some(effect);
        }
        let defined = table_of(self.own_member(self.generic_target(token))) == METHOD_DEF;
        if defined || effect.calls == Calls::Own {
            return None;
        }
        // A library method changes its own object, and an array it is given.
        let sig = self.assembly.method_sig(token).unwrap_or_default();
        let shared = |param: &String| {
            param.ends_with(']') || ["System.Span", "System.Memory"].iter().any(|ty| param.starts_with(ty))
        };
        if !sig.params.iter().any(shared) {
            effect.writes.remove(&Place::Memory);
        }
        effect.calls = Calls::None;
        Some(effect)
    }

    /// Whether a call of `token` on a structure leaves the structure as it was.
    pub fn only_reads(&self, name: &str, token: u32) -> bool {
        if table_of(self.own_member(self.generic_target(token))) == METHOD_DEF {
            let effect = self.effect_of(name, token);
            // `this = default` stores through the address.
            return effect.own.is_empty() && !effect.writes.contains(&Place::Memory) && effect.calls != Calls::Own;
        }
        self.assembly.method_name(token).rsplit("::").next().is_some_and(|method| method.starts_with("get_"))
    }

    fn effect_of(&self, name: &str, token: u32) -> Effect {
        self.callee_effect(name, token, &mut Walk { active: Vec::new(), partial: false, left: BUDGET })
    }

    fn callee_effect(&self, name: &str, token: u32, walk: &mut Walk) -> Effect {
        let token = self.own_member(self.generic_target(token));
        match table_of(token) {
            METHOD_DEF => {}
            MEMBER_REF if name != "calli" => return self.library_effect(token),
            _ => return Effect::unknown(),
        }
        let Some(method) = self.assembly.method(token) else { return Effect::unknown() };
        // P/Invoke.
        if method.flags & 0x2000 != 0 {
            return Effect::library();
        }
        // A virtual method that is not final, of a type that is not sealed, may be another type's.
        let owner = self.assembly.type_def(method.owner);
        let dispatched =
            name == "callvirt" && method.flags & 0x60 == 0x40 && owner.is_none_or(|ty| ty.flags & 0x100 == 0);
        let row = row_of(token);
        let code = self.code(row);
        if dispatched || code.is_empty() {
            return Effect::unknown();
        }
        let known = &self.effects[row as usize - 1];
        if let Some(effect) = known.get() {
            return effect.clone();
        }
        if walk.active.contains(&row) {
            // What it does is being added already.
            walk.partial = true;
            return Effect::default();
        }
        if walk.active.len() >= DEPTH || walk.left < code.len() {
            walk.partial = true;
            return Effect::unknown();
        }
        walk.left -= code.len();
        walk.active.push(row);
        let outer = std::mem::replace(&mut walk.partial, false);
        let mut effect = Effect::default();
        let mut previous = "";
        let instance = method.flags & 0x10 == 0;
        super::walk::walk(
            self.assembly,
            code,
            &nothing_known(&HashMap::new(), &HashMap::new()),
            |instruction, stack| {
                if effect.calls != Calls::Own {
                    self.add(&mut effect, instruction, previous, (stack, instance), walk);
                }
                previous = instruction.name;
            },
        );
        walk.active.pop();
        if !walk.partial || walk.active.is_empty() {
            let _ = known.set(effect.clone());
        }
        walk.partial |= outer;
        effect
    }

    /// Adds what one instruction of a method does; `stack` is the stack before it, in an instance
    /// method or not.
    fn add(
        &self,
        effect: &mut Effect,
        instruction: &Instruction,
        previous: &str,
        (stack, instance): (&[Sym], bool),
        walk: &mut Walk,
    ) {
        let name = instruction.name;
        let on_this = |above: usize| instance && object(stack, above) == Sym::First;
        effect.leaks |= (name.starts_with("st") && on_this(0)) || name == "calli";
        match (&instruction.operand, name) {
            (Operand::Token(token), "ldfld" | "ldsfld") => {
                effect.reads.insert(self.field_place(*token));
            }
            (Operand::Token(token), "stfld") if on_this(1) => {
                effect.own.insert(self.field_place(*token));
            }
            (Operand::Token(token), "stfld" | "stsfld") => {
                effect.writes.insert(self.field_place(*token));
            }
            (Operand::Token(token), "ldflda" | "ldsflda") => {
                let place = self.field_place(*token);
                effect.reads.insert(place);
                if name == "ldflda" && on_this(0) { &mut effect.own } else { &mut effect.writes }.insert(place);
            }
            (Operand::Token(token), "newobj") => {
                // What the constructor stores through `this` stays in the new object.
                let callee = self.callee_effect(name, *token, walk);
                let given = self.assembly.method_sig(*token).unwrap_or_default().params.len();
                let leaks = (0..given).any(on_this);
                effect.merge(&Effect { own: BTreeSet::new(), leaks, ..callee });
            }
            (Operand::Token(token), "call" | "callvirt" | "jmp" | "calli") => {
                let callee = self.callee_effect(name, *token, walk);
                let sig = self.assembly.method_sig(*token).unwrap_or_default();
                let same = name != "calli" && sig.has_this && on_this(sig.params.len());
                let leaks =
                    (0..sig.params.len()).any(on_this) || (same && (callee.leaks || callee.calls == Calls::Own));
                effect.merge(&Effect { leaks, ..if same { callee } else { callee.on_an_object() } });
            }
            _ if name.starts_with("ldelem") || name.starts_with("ldind") || name == "ldobj" => {
                effect.reads.insert(Place::Memory);
            }
            // A local set to its default value.
            (_, "initobj") if previous.starts_with("ldloca") => {}
            _ if name.starts_with("stelem")
                || name.starts_with("stind")
                || matches!(name, "stobj" | "initobj" | "cpobj" | "cpblk" | "initblk") =>
            {
                effect.writes.insert(Place::Memory);
            }
            _ => {}
        }
    }

    /// What a method of another assembly does, as far as its name and parameters say.
    fn library_effect(&self, token: u32) -> Effect {
        let full = self.assembly.method_name(token);
        let (owner, method) = full.rsplit_once("::").unwrap_or(("", &full));
        if owner == "object" {
            // `ToString`, `Equals` and `GetHashCode` may be a type's own.
            let own = matches!(method, "ToString" | "Equals" | "GetHashCode" | "Finalize");
            return if own { Effect::unknown() } else { Effect::default() };
        }
        let plain = owner.split('<').next().unwrap_or(owner);
        let sig = self.assembly.method_sig(token).unwrap_or_default();
        // `string.Concat(object)` calls the object's own `ToString`.
        let any_object = sig.params.iter().any(|param| param.starts_with("object"));
        // One that returns nothing stores into what it is given (`string.CopyTo`).
        if (PURE.contains(&plain) && !any_object && sig.ret != "void") || method.starts_with("op_") {
            // It may read an array it is given.
            return Effect { reads: BTreeSet::from([Place::Memory]), ..Effect::default() };
        }
        let short = plain.rsplit('.').next().unwrap_or(plain);
        let interface = short.strip_prefix('I').is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_uppercase()));
        // A delegate it is given or that it is, and an interface the assembly may implement.
        let calls_back = interface
            || (PURE.contains(&plain) && any_object)
            || matches!(method, "Invoke" | "BeginInvoke" | "DynamicInvoke")
            || sig.params.iter().any(|param| {
                ["System.Func", "System.Action", "System.Predicate", "System.Comparison", "System.Converter"]
                    .iter()
                    .any(|delegate| param.starts_with(delegate))
            });
        if calls_back {
            return Effect::unknown();
        }
        Effect::library()
    }
}

/// The value `above` slots under the top of the stack; one the walk lost track of is unknown.
fn object(stack: &[Sym], above: usize) -> Sym {
    stack.len().checked_sub(above + 1).map_or(Sym::Unknown, |slot| stack[slot])
}

/// A walk that follows no constants.
const fn nothing_known<'k>(constants: &'k HashMap<u32, Const>, fields: &'k HashMap<(u32, u32), Const>) -> Known<'k> {
    Known { constants, fields }
}
