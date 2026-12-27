/*
 * xref — Ultra blazing fast cross-references of an x86-64 ELF binary
 * Copyright (c) 2026 Alexander Panasenko
 *
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A method can be called without being named: a call of the interface method it implements or of the
//! base method it overrides reaches it. The `InterfaceImpl` and `MethodImpl` tables and the base
//! types say which those are (#468).

// Metadata rows and indexes are at most 24 bits: the casts below keep them.
#![allow(clippy::cast_possible_truncation)]

use std::collections::HashMap;

use super::assembly::{Assembly, MethodDef, TypeDef};
use super::deobf::tokens::generic_definition;
use super::open::{fits, open_scope};
use super::signature::Reader;
use super::tables::{
    INTERFACE_IMPL, MEMBER_REF, METHOD_DEF, METHOD_IMPL, METHOD_SPEC, TYPE_DEF, TYPE_REF, TYPE_SPEC, row_of, table_of,
};

/// `Virtual` and `NewSlot` in a method's flags.
pub const VIRTUAL: u16 = 0x0040;
pub const NEW_SLOT: u16 = 0x0100;
/// The most base types and interfaces followed.
pub const MOST: usize = 64;

/// A method that a call may name to reach another one.
pub struct Slot {
    /// `ISink::Send`.
    pub name: String,
    /// The method tokens that name it.
    pub tokens: Vec<u32>,
    /// `implements` or `overrides`.
    pub how: &'static str,
}

/// The interfaces each type implements, by the row of the type, as tokens.
pub struct Interfaces(HashMap<u32, Vec<u32>>);

impl Interfaces {
    pub fn read(assembly: &Assembly) -> Self {
        let t = &assembly.md.tables;
        let mut found: HashMap<u32, Vec<u32>> = HashMap::new();
        for row in 1..=t.rows[INTERFACE_IMPL] {
            found.entry(t.get(INTERFACE_IMPL, row, 0)).or_default().push(t.coded(INTERFACE_IMPL, row, 1));
        }
        Self(found)
    }

    pub fn of(&self, ty: &TypeDef) -> &[u32] {
        self.0.get(&row_of(ty.token)).map_or(&[], Vec::as_slice)
    }
}

/// The name of the type `token` in the code of a type whose generic parameters are `scope`, and its type
/// arguments.
pub fn named_in(assembly: &Assembly, scope: &[String], token: u32) -> (String, Vec<String>) {
    if table_of(token) != TYPE_SPEC {
        return (assembly.type_name(token), Vec::new());
    }
    let blob = assembly.md.heaps.blob(assembly.md.tables.get(TYPE_SPEC, row_of(token), 0));
    let reader = || {
        let mut reader = Reader::new(blob, |inner| assembly.type_name(inner));
        reader.type_params = scope.to_vec();
        reader
    };
    let name = reader().read_type().unwrap_or_else(|| assembly.type_name(token));
    (name, reader().generic_args().unwrap_or_default())
}

/// The type of this assembly that `token` names, itself or as a generic instance.
pub fn own_type(assembly: &Assembly, token: u32) -> Option<&TypeDef> {
    match table_of(token) {
        TYPE_DEF => assembly.type_def(row_of(token)),
        TYPE_SPEC => {
            let blob = assembly.md.heaps.blob(assembly.md.tables.get(TYPE_SPEC, row_of(token), 0));
            assembly.type_def(generic_definition(blob)?)
        }
        _ => None,
    }
}

/// The parameter types of `method`, with `args` for the parameters of its type.
fn params(assembly: &Assembly, method: &MethodDef, args: &[String]) -> Vec<String> {
    let mut reader = Reader::new(assembly.md.heaps.blob(method.signature), |inner| assembly.type_name(inner));
    let own = assembly.type_def(method.owner).map(|ty| ty.generic_params.clone()).unwrap_or_default();
    reader.type_params = if args.is_empty() { own } else { args.to_vec() };
    // The names of a method's own parameters do not matter: `Map<A>(A)` overrides `Map<B>(B)`.
    reader.method().map(|sig| sig.params).unwrap_or_default()
}

/// The references to a method like `method` with the parameters `wanted` of the type `owner` of another
/// assembly, called `text`.
fn references(assembly: &Assembly, owner: u32, text: &str, method: &MethodDef, wanted: &[String]) -> Vec<u32> {
    let t = &assembly.md.tables;
    let of_own = |row: u32| {
        let blob = assembly.md.heaps.blob(t.get(MEMBER_REF, row, 2));
        let sig = Reader::new(blob, |inner| assembly.type_name(inner)).method();
        sig.map(|sig| sig.generic_count as usize)
    };
    // A call in generic code names the type with its own parameters, which may be these (#509).
    let _open = open_scope();
    let named = (1..=t.rows[MEMBER_REF])
        .filter(|&row| {
            let parent = t.coded(MEMBER_REF, row, 0);
            matches!(table_of(parent), TYPE_REF | TYPE_SPEC)
                && assembly.md.heaps.string(t.get(MEMBER_REF, row, 1)) == method.name
                && (parent == owner || fits(&assembly.type_name(parent), text))
                && of_own(row) == Some(method.generic_params.len())
        })
        .map(|row| (MEMBER_REF as u32) << 24 | row)
        .filter(|&token| {
            assembly.instance_params(token).is_some_and(|params| {
                params.len() == wanted.len() && params.iter().zip(wanted).all(|(param, want)| fits(param, want))
            })
        });
    // With the instances of a generic method: `provider.Execute<int>(e)`.
    let tokens: std::collections::BTreeSet<u32> =
        named.flat_map(|token| super::xrefs::method_tokens(assembly, token)).collect();
    tokens.into_iter().collect()
}

/// The slot of `method` in the type `token` (an interface, or a base type), named in the code of a type
/// whose generic parameters are `scope`; `inherited` are the type arguments with which that type
/// inherits `method`, none for the parameters of its own type.
pub fn slot_in(
    assembly: &Assembly,
    method: &MethodDef,
    (scope, inherited): (&[String], &[String]),
    token: u32,
    how: &'static str,
) -> Option<Slot> {
    let (text, args) = named_in(assembly, scope, token);
    let wanted = params(assembly, method, inherited);
    if let Some(target) = own_type(assembly, token) {
        let declared =
            target.methods.clone().filter_map(|row| assembly.methods.get(row as usize - 1)).find(|other| {
                let spelled = assembly.obfuscated_name(other.token).unwrap_or(&other.name);
                let own = assembly.obfuscated_name(method.token).unwrap_or(&method.name);
                other.flags & VIRTUAL != 0
                    && spelled == own
                    && other.generic_params.len() == method.generic_params.len()
                    && params(assembly, other, &args) == wanted
            })?;
        let tokens = super::xrefs::method_tokens(assembly, declared.token);
        // Another instance of the generic interface has other implementations.
        let same = |&token: &u32| {
            let tables = &assembly.md.tables;
            let member =
                if table_of(token) == METHOD_SPEC { tables.coded(METHOD_SPEC, row_of(token), 0) } else { token };
            table_of(member) != MEMBER_REF || args.is_empty() || args.iter().any(|arg| scope.contains(arg)) || {
                // A parameter of the calling code may stand for the argument (#509).
                let _open = open_scope();
                fits(&assembly.type_name(tables.coded(MEMBER_REF, row_of(member), 0)), &text)
            }
        };
        let tokens = tokens.into_iter().filter(same).collect();
        return Some(Slot { name: format!("{text}::{}", declared.name), tokens, how });
    }
    let _names = super::signature::Scope::of(scope, &[]);
    let tokens = references(assembly, token, &text, method, &wanted);
    (!tokens.is_empty()).then(|| Slot { name: format!("{text}::{}", method.name), tokens, how })
}

/// The interface methods `method` implements and the base methods it overrides.
pub fn slots(assembly: &Assembly, interfaces: &Interfaces, method: &MethodDef) -> Vec<Slot> {
    let t = &assembly.md.tables;
    let Some(owner) = assembly.type_def(method.owner).filter(|_| method.flags & VIRTUAL != 0) else {
        return Vec::new();
    };
    let mut found: Vec<Slot> = Vec::new();
    // `void ISink.Send(string s)`: the table names the declaration. It wins over a name.
    let mut stated = Vec::new();
    for row in (1..=t.rows[METHOD_IMPL]).filter(|&row| t.get(METHOD_IMPL, row, 0) == row_of(owner.token)) {
        let (body, declaration) = (t.coded(METHOD_IMPL, row, 1), t.coded(METHOD_IMPL, row, 2));
        let name = assembly.method_name(declaration);
        if body == method.token {
            let tokens = super::xrefs::method_tokens(assembly, declaration);
            found.push(Slot { name: name.clone(), tokens, how: "implements" });
        }
        stated.push(name);
    }
    for (ty, inherited) in heirs(assembly, interfaces, owner, method) {
        for &interface in interfaces.of(ty) {
            let slot = slot_in(assembly, method, (&ty.generic_params, &inherited), interface, "implements");
            found.extend(slot.filter(|slot| !stated.contains(&slot.name)));
        }
    }
    if method.flags & NEW_SLOT == 0 {
        // `D : B<int>`, `B<T> : A<T>`: what `A` gets is known through `B`.
        let (mut ty, mut scope) = (owner, owner.generic_params.clone());
        let wanted = params(assembly, method, &[]);
        let mut overrides = Vec::new();
        for _ in 0..MOST {
            if ty.extends == 0 {
                break;
            }
            overrides.extend(slot_in(assembly, method, (&scope, &[]), ty.extends, "overrides"));
            let Some(base) = own_type(assembly, ty.extends) else {
                // Every chain of base types ends at `object` (#513).
                overrides.extend(super::foreign::object_slot(assembly, method, ty.extends));
                break;
            };
            scope = named_in(assembly, &scope, ty.extends).1;
            ty = base;
            // A base type may implement an interface with the method overridden here (#510).
            for &interface in interfaces.of(ty) {
                let slot = slot_in(assembly, method, (&scope, &[]), interface, "implements");
                found.extend(slot.filter(|slot| !stated.contains(&slot.name)));
            }
            // A `new virtual` method starts the slot: the methods above it are others (#510).
            if introduces(assembly, ty, &scope, method, &wanted) {
                break;
            }
        }
        found.extend(overrides);
    }
    let mut names = std::collections::HashSet::new();
    found.retain(|slot| names.insert(slot.name.clone()));
    found
}

/// The types with interfaces that `method` can implement: `owner`, and those that inherit it from
/// there and do not have their own. With the type arguments `owner` gets in each: `int` for the `T` of
/// `B<T>` in `D : B<int>, ISink<int>`.
fn heirs<'a>(
    assembly: &'a Assembly,
    interfaces: &Interfaces,
    owner: &'a TypeDef,
    method: &MethodDef,
) -> Vec<(&'a TypeDef, Vec<String>)> {
    let mut found = vec![(owner, Vec::new())];
    for ty in assembly.types.iter().filter(|ty| ty.token != owner.token && !interfaces.of(ty).is_empty()) {
        // The types on the way to `owner`, each with the arguments it gets.
        let mut way = vec![(ty, ty.generic_params.clone())];
        while let Some((at, scope)) = way.last().filter(|_| way.len() <= MOST) {
            let Some(base) = own_type(assembly, at.extends) else { break };
            let args = named_in(assembly, scope, at.extends).1;
            if base.token == owner.token {
                let wanted = params(assembly, method, &args);
                if !way.iter().any(|(ty, scope)| defines(assembly, ty, scope, method, &wanted)) {
                    found.push((ty, args));
                }
                break;
            }
            way.push((base, args));
        }
    }
    found
}

/// Whether `ty`, with the type arguments `scope`, has a method like `method` with the parameters
/// `wanted`.
fn defines(assembly: &Assembly, ty: &TypeDef, scope: &[String], method: &MethodDef, wanted: &[String]) -> bool {
    let mut methods = ty.methods.clone().filter_map(|row| assembly.methods.get(row as usize - 1));
    methods.any(|other| {
        other.name == method.name
            && other.generic_params.len() == method.generic_params.len()
            && params(assembly, other, scope) == wanted
    })
}

/// Whether `ty`, with the type arguments `scope`, starts a slot with a `newslot virtual` method like
/// `method` with the parameters `wanted`.
fn introduces(assembly: &Assembly, ty: &TypeDef, scope: &[String], method: &MethodDef, wanted: &[String]) -> bool {
    let mut methods = ty.methods.clone().filter_map(|row| assembly.methods.get(row as usize - 1));
    methods.any(|other| {
        other.flags & (VIRTUAL | NEW_SLOT) == VIRTUAL | NEW_SLOT
            && other.name == method.name
            && other.generic_params.len() == method.generic_params.len()
            && params(assembly, other, scope) == wanted
    })
}

/// The most methods one name may stand for when their slots are looked up.
pub const MOST_METHODS: usize = 16;

/// The methods defined here among `tokens`, each with the slots a call may reach it through that
/// `tokens` do not name already; none when a name stands for many methods.
pub fn through<'a>(assembly: &'a Assembly, tokens: &[u32]) -> Vec<(&'a MethodDef, Slot)> {
    let own = tokens.iter().filter(|&&token| table_of(token) == METHOD_DEF);
    let methods: Vec<&MethodDef> = own.filter_map(|&token| assembly.method(token)).collect();
    if methods.is_empty() || methods.len() > MOST_METHODS {
        return Vec::new();
    }
    let interfaces = Interfaces::read(assembly);
    let mut found = Vec::new();
    for method in methods {
        let slots = slots(assembly, &interfaces, method).into_iter();
        found.extend(slots.filter(|slot| slot.tokens.iter().any(|t| !tokens.contains(t))).map(|slot| (method, slot)));
    }
    found
}
