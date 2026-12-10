/*
 * XRef — the delegate map a run-time initializer builds from a resource, recovered statically (#371)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Some obfuscators assign no delegate field in code. The static constructor of each type holding
//! delegate fields passes the type's handle (`ldtoken`) to one initializer, which decrypts a
//! manifest resource into a `Dictionary<int, int>` of field tokens to method tokens once, stores
//! it into a static field, and then makes each field's delegate by reflection. The evaluator runs
//! that initializer up to the store and never runs the reflection. Each entry whose key is the
//! token of a delegate field and whose value (without the two top bits, which flag a virtual or
//! instance call) is a method token makes the field stand for that method.

use std::collections::{HashMap, HashSet};

use super::Analysis;
use super::eval::Machine;
use crate::dotnet::il::Operand;
use crate::dotnet::tables::{FIELD, MEMBER_REF, METHOD_DEF, TYPE_DEF, row_of, table_of};

/// The initializers static constructors call with a type handle, each with the first such type.
fn initializers(analysis: &Analysis) -> Vec<(u32, u32)> {
    let assembly = analysis.assembly;
    let mut found: Vec<(u32, u32)> = Vec::new();
    for method in assembly.methods.iter().filter(|method| method.name == ".cctor") {
        let code = analysis.code(row_of(method.token));
        let handle = code.iter().find_map(|instruction| match (instruction.name, &instruction.operand) {
            ("ldtoken", Operand::Token(token)) if table_of(*token) == TYPE_DEF => Some(*token),
            _ => None,
        });
        let Some(handle) = handle else { continue };
        for instruction in code {
            let ("call", Operand::Token(token)) = (instruction.name, &instruction.operand) else { continue };
            let takes_handle = assembly.method(*token).is_some()
                && assembly.method_sig(*token).is_some_and(|sig| {
                    !sig.has_this && sig.params.len() == 1 && sig.params[0] == "System.RuntimeTypeHandle"
                });
            if takes_handle && !found.iter().any(|(known, _)| known == token) {
                found.push((*token, handle));
            }
        }
    }
    found
}

/// The names of the assembly's delegate types.
fn delegate_types(analysis: &Analysis) -> HashSet<String> {
    let assembly = analysis.assembly;
    assembly
        .types
        .iter()
        .filter(|ty| ty.extends != 0 && assembly.type_name(ty.extends) == "System.MulticastDelegate")
        .map(|ty| assembly.def_name(ty))
        .collect()
}

/// The delegate fields the run-time initializers map, with the method each stands for.
pub fn runtime_map(analysis: &Analysis) -> HashMap<u32, u32> {
    let initializers = initializers(analysis);
    if initializers.is_empty() {
        return HashMap::new();
    }
    let assembly = analysis.assembly;
    let delegates = delegate_types(analysis);
    let rows = &assembly.md.tables.rows;
    let mut map = HashMap::new();
    for (initializer, handle) in initializers {
        let Some(entries) = Machine::new(analysis).initializer_map(initializer, handle) else { continue };
        for (key, value) in entries {
            // The two top bits flag how to call the method (virtually, on an instance); the table
            // byte under them is 0x06 or 0x0a.
            let (field, method) = (key.cast_unsigned(), value.cast_unsigned() & 0x3fff_ffff);
            let is_delegate = table_of(field) == FIELD
                && assembly
                    .fields
                    .get(row_of(field).wrapping_sub(1) as usize)
                    .is_some_and(|def| delegates.contains(&assembly.field_type(def)));
            let is_method = match table_of(method) {
                METHOD_DEF => assembly.method(method).is_some(),
                MEMBER_REF => (1..=rows[MEMBER_REF]).contains(&row_of(method)),
                _ => false,
            };
            if is_delegate && is_method {
                map.insert(field, method);
            }
        }
    }
    map
}
