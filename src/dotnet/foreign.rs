/*
 * xref — Ultra blazing fast cross-references of an x86-64 ELF binary
 * Copyright (c) 2026 Alexander Panasenko
 *
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A method may implement or override one of another assembly, which calls it where this file does not
//! show (#513). The flags say so: `newslot virtual` implements an interface method, `virtual` alone
//! overrides a base method.

// Metadata rows and indexes are at most 24 bits: the casts below keep them.
#![allow(clippy::cast_possible_truncation)]

use super::assembly::{Assembly, MethodDef};
use super::slots::{Interfaces, MOST, NEW_SLOT, Slot, VIRTUAL, named_in, own_type, slot_in, slots};
use super::tables::{ASSEMBLY_REF, METHOD_DEF, TYPE_REF, TYPE_SPEC, row_of, table_of};

/// `Final` in a method's flags.
const FINAL: u16 = 0x0020;

/// The slot of `object` for an override of one of its methods whose base type `base` is of another
/// assembly: every chain of base types ends there.
pub fn object_slot(assembly: &Assembly, method: &MethodDef, base: u32) -> Option<Slot> {
    if !matches!(method.name.as_str(), "ToString" | "Equals" | "GetHashCode" | "Finalize")
        || assembly.type_name(base) == "object"
    {
        return None;
    }
    let t = &assembly.md.tables;
    let object = (1..=t.rows[TYPE_REF])
        .map(|row| (TYPE_REF as u32) << 24 | row)
        .find(|&token| assembly.type_name(token) == "object")?;
    slot_in(assembly, method, (&[], &[]), object, "overrides")
}

/// The assembly that defines the type `token`, when that is another one.
pub fn defined_in(assembly: &Assembly, token: u32) -> Option<String> {
    let t = &assembly.md.tables;
    let mut row = match table_of(token) {
        TYPE_REF => row_of(token),
        TYPE_SPEC => generic_ref(assembly.md.heaps.blob(t.get(TYPE_SPEC, row_of(token), 0)))?,
        _ => return None,
    };
    for _ in 0..MOST {
        let scope = t.coded(TYPE_REF, row, 0);
        match table_of(scope) {
            ASSEMBLY_REF => return Some(assembly.md.heaps.string(t.get(ASSEMBLY_REF, row_of(scope), 6)).to_owned()),
            // A nested type is in the assembly of the type around it.
            TYPE_REF if row_of(scope) != row => row = row_of(scope),
            _ => return None,
        }
    }
    None
}

/// The `TypeRef` row a `TypeSpec` blob instantiates (`GENERICINST CLASS|VALUETYPE TypeRef ...`).
fn generic_ref(blob: &[u8]) -> Option<u32> {
    let [0x15, 0x11 | 0x12, rest @ ..] = blob else { return None };
    let value = match *rest.first()? {
        byte if byte & 0x80 == 0 => u32::from(byte),
        byte if byte & 0xc0 == 0x80 => (u32::from(byte & 0x3f) << 8) | u32::from(*rest.get(1)?),
        byte => {
            (u32::from(byte & 0x1f) << 24)
                | (u32::from(*rest.get(1)?) << 16)
                | (u32::from(*rest.get(2)?) << 8)
                | u32::from(*rest.get(3)?)
        }
    };
    (value & 3 == 1).then_some(value >> 2)
}

/// A line for each method among `tokens` that implements or overrides a method of another assembly
/// for which this file has no call: the calls may be there. `shown` are the slots that the answer names.
pub fn notes(assembly: &Assembly, tokens: &[u32], shown: &[String]) -> Vec<String> {
    let own = tokens.iter().filter(|&&token| table_of(token) == METHOD_DEF);
    let methods: Vec<&MethodDef> = own.filter_map(|&token| assembly.method(token)).collect();
    if methods.is_empty() || methods.len() > super::slots::MOST_METHODS {
        return Vec::new();
    }
    let interfaces = Interfaces::read(assembly);
    let mut lines = Vec::new();
    for method in methods.into_iter().filter(|method| method.flags & VIRTUAL != 0) {
        let Some(owner) = assembly.type_def(method.owner) else { continue };
        let found = slots(assembly, &interfaces, method);
        let has = |how: &str| found.iter().any(|slot| slot.how == how);
        let tail = "calls through it in other files are not listed";
        // C# marks a method that is not virtual in the source and implements an interface method
        // `newslot virtual final`; a `virtual` one may start a slot of its own.
        if method.flags & NEW_SLOT != 0 {
            if method.flags & FINAL == 0 {
                continue;
            }
            let ty = assembly.def_name(owner);
            for &interface in interfaces.of(owner) {
                if let Some(from) = defined_in(assembly, interface) {
                    let name = named_in(assembly, &owner.generic_params, interface).0;
                    if shown.iter().any(|slot| slot.strip_prefix(&name).is_some_and(|rest| rest.starts_with("::"))) {
                        continue;
                    }
                    lines.push(format!("{ty} implements {name} of {from}: {tail}"));
                }
            }
            continue;
        }
        if has("overrides") {
            continue;
        }
        // The first base type of another assembly has the method or a base type of it has.
        let (mut ty, mut scope) = (owner, owner.generic_params.clone());
        for _ in 0..MOST {
            if ty.extends == 0 {
                break;
            }
            if let Some(from) = defined_in(assembly, ty.extends) {
                let base = named_in(assembly, &scope, ty.extends).0;
                let name = assembly.method_name(method.token);
                lines.push(format!("{name} overrides a method of {base} of {from}: {tail}"));
                break;
            }
            let Some(base) = own_type(assembly, ty.extends) else { break };
            scope = named_in(assembly, &scope, ty.extends).1;
            ty = base;
        }
    }
    lines
}
