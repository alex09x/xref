/*
 * XRef — generated names for the members an obfuscator renamed, from their roles (#387)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! In an assembly that looks obfuscated, the members nothing outside the assembly can see carry
//! the obfuscator's names: random strings or misleading dictionary words. One pass over the whole
//! assembly names them from what they do, in this order: a setter next to a getter `get_X` of the
//! same field is `set_X`; an add and remove pair over one delegate field is `add_E` / `remove_E`;
//! a field a getter returns is `<X>k__BackingField`, and one a single getter reads is `_x`; every
//! other such method is `<Type>_m<N>`. Special names, virtual methods (overrides and interface
//! implementations keep the name their declaration gives), external methods and the entry point
//! keep theirs.

// Metadata rows and indexes are at most 24 bits: the casts below keep them.
#![allow(clippy::cast_possible_truncation)]

use std::collections::{BTreeMap, HashMap, HashSet};

use super::Analysis;
use crate::dotnet::assembly::{Assembly, MethodDef};
use crate::dotnet::il::{Instruction, Operand};
use crate::dotnet::tables::{FIELD, row_of, table_of};

/// The `Event` and `MethodSemantics` tables.
const EVENT: usize = 0x14;
const METHOD_SEMANTICS: usize = 0x18;

/// The generated name of each renamed member, by token; empty unless the assembly shows a sign
/// only an obfuscator leaves. A portable PDB found next to the assembly later gives the members
/// their own names back (`attach_pdb`).
pub fn generate(analysis: &Analysis) -> HashMap<u32, String> {
    if !analysis.obfuscated() {
        return HashMap::new();
    }
    let mut names = HashMap::new();
    for row in 1..=analysis.assembly.types.len() as u32 {
        name_type(analysis, row, &mut names);
    }
    names
}

/// Whether `TypeDef` row `row` is visible outside the assembly, through its enclosing types.
fn type_visible(assembly: &Assembly, mut row: u32) -> bool {
    for _ in 0..64 {
        let Some(ty) = assembly.type_def(row) else { return false };
        match ty.flags & 7 {
            1 => return true,
            // Nested public, family, or family or assembly: as visible as the enclosing type.
            2 | 4 | 7 if ty.enclosing != 0 && ty.enclosing != row => row = ty.enclosing,
            _ => return false,
        }
    }
    false
}

/// Whether a member with access bits `flags` of `TypeDef` row `owner` is hidden from other
/// assemblies: private, internal or private protected, or in a type they cannot see.
fn hidden(assembly: &Assembly, flags: u16, owner: u32) -> bool {
    !matches!(flags & 7, 4..=6) || !type_visible(assembly, owner)
}

/// A name the compiler or the runtime gives: constructors, operators, compiler-generated members.
fn special(name: &str) -> bool {
    name.starts_with('.') || name.starts_with("op_") || name.contains('<')
}

/// Whether a method's name is one the obfuscator chose and xref replaces.
fn renamed_method(assembly: &Assembly, method: &MethodDef) -> bool {
    hidden(assembly, method.flags, method.owner)
        && !special(&method.name)
        // SpecialName (property and event accessors), virtual, P/Invoke.
        && method.flags & (0x0800 | 0x0040 | 0x2000) == 0
        // Runtime-implemented or an internal call.
        && method.impl_flags & 0x1003 == 0
        && method.body.is_some()
        && method.token != assembly.cli.entry_point
}

/// The instructions of a method, without `nop`s.
fn plain<'a>(analysis: &'a Analysis, method: &MethodDef) -> Vec<&'a Instruction> {
    analysis.code(row_of(method.token)).iter().filter(|instruction| instruction.name != "nop").collect()
}

/// The field of this assembly that `instruction` uses with the opcode `name`. A generic type names its
/// own field through a reference (#464).
fn field_of(analysis: &Analysis, instruction: &Instruction, name: &str) -> Option<u32> {
    let Operand::Token(token) = instruction.operand else { return None };
    let own = analysis.own_member(token);
    (instruction.name == name && table_of(own) == FIELD).then_some(own)
}

/// The field an instance getter only returns: `ldarg.0; ldfld F; ret`.
fn returned_field(analysis: &Analysis, method: &MethodDef) -> Option<u32> {
    match plain(analysis, method).as_slice() {
        [this, load, ret] if method.flags & 0x10 == 0 && this.name == "ldarg.0" && ret.name == "ret" => {
            field_of(analysis, load, "ldfld")
        }
        _ => None,
    }
}

/// The field an instance `void M(T value)` only stores: `ldarg.0; ldarg.1; stfld F; ret`.
fn stored_field(analysis: &Analysis, method: &MethodDef) -> Option<u32> {
    let sig = analysis.assembly.method_sig(method.token)?;
    if !sig.has_this || sig.ret != "void" || sig.params.len() != 1 {
        return None;
    }
    match plain(analysis, method).as_slice() {
        [this, value, store, ret] if this.name == "ldarg.0" && value.name == "ldarg.1" && ret.name == "ret" => {
            field_of(analysis, store, "stfld")
        }
        _ => None,
    }
}

/// The delegate field an instance `void M(D value)` combines with (`true`) or removes from
/// (`false`) its argument, directly or in the compiler's `Interlocked.CompareExchange` loop.
fn accessor(analysis: &Analysis, method: &MethodDef) -> Option<(u32, bool)> {
    let assembly = analysis.assembly;
    let sig = assembly.method_sig(method.token)?;
    if !sig.has_this || sig.ret != "void" || sig.params.len() != 1 {
        return None;
    }
    let (mut field, mut combine) = (None, None);
    for instruction in plain(analysis, method) {
        let Operand::Token(token) = instruction.operand else { continue };
        let token = analysis.own_member(token);
        match instruction.name {
            "ldfld" | "ldflda" | "stfld" if table_of(token) == FIELD => {
                if field.is_some_and(|known| known != token) {
                    return None;
                }
                field = Some(token);
            }
            "call" => match assembly.method_name(token).as_str() {
                "System.Delegate::Combine" => combine = Some(true),
                "System.Delegate::Remove" => combine = Some(false),
                _ => {}
            },
            _ => {}
        }
    }
    Some((field?, combine?))
}

/// The name of the `Event` row `MethodSemantics` links method row `row` to, when it is a plain
/// identifier (an unreadable one counts as renamed).
fn event_name(assembly: &Assembly, row: u32) -> Option<String> {
    let t = &assembly.md.tables;
    let link = (1..=t.rows[METHOD_SEMANTICS]).find(|&link| t.get(METHOD_SEMANTICS, link, 1) == row)?;
    let event = t.coded(METHOD_SEMANTICS, link, 2);
    if table_of(event) != EVENT {
        return None;
    }
    let name = assembly.md.heaps.string(t.get(EVENT, row_of(event), 1));
    let mut chars = name.chars();
    let plain = chars.next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_');
    plain.then(|| name.to_owned())
}

/// `X` in camel case with a leading underscore: `_label` for `Label`.
fn camel(name: &str) -> String {
    let mut chars = name.chars();
    chars.next().map_or_else(String::new, |first| format!("_{}{}", first.to_lowercase(), chars.as_str()))
}

/// The property a field's generated name comes from: `X` of `<X>k__BackingField` or of `_x`.
fn property_of(name: &str) -> Option<String> {
    if let Some(inner) = name.strip_prefix('<').and_then(|rest| rest.strip_suffix(">k__BackingField")) {
        return Some(inner.to_owned());
    }
    let mut chars = name.strip_prefix('_')?.chars();
    chars.next().map(|first| format!("{}{}", first.to_uppercase(), chars.as_str()))
}

/// Numbers the names that several of the members `tokens` got, or that a member keeping its name
/// (`kept`) has: `_price1`, `_price2`, in token order. None of them reads as the only one.
fn number(names: &mut HashMap<u32, String>, mut tokens: Vec<u32>, kept: &HashSet<&str>) {
    tokens.sort_unstable();
    let mut uses: HashMap<String, usize> = HashMap::new();
    for name in tokens.iter().filter_map(|token| names.get(token)) {
        *uses.entry(name.clone()).or_default() += 1;
    }
    let mut taken: HashSet<String> = uses.keys().cloned().chain(kept.iter().map(|&name| name.to_owned())).collect();
    for token in tokens {
        let Some(name) = names.get_mut(&token) else { continue };
        if uses.get(name.as_str()) == Some(&1) && !kept.contains(name.as_str()) {
            continue;
        }
        // `<Price>k__BackingField` is numbered inside, so that its property still reads.
        let (head, tail) = name.find('>').map_or((name.as_str(), ""), |at| name.split_at(at));
        // One of these is free: there are more of them than names taken.
        let numbered =
            (1..=taken.len() + 1).map(|count| format!("{head}{count}{tail}")).find(|name| !taken.contains(name));
        if let Some(numbered) = numbered {
            taken.insert(numbered.clone());
            *name = numbered;
        }
    }
}

fn name_type(analysis: &Analysis, row: u32, names: &mut HashMap<u32, String>) {
    let assembly = analysis.assembly;
    let Some(ty) = assembly.type_def(row) else { return };
    let short = ty.name.split('`').next().unwrap_or(&ty.name).to_owned();
    let methods: Vec<&MethodDef> =
        ty.methods.clone().filter_map(|row| assembly.methods.get(row as usize - 1)).collect();
    let renamed: Vec<&MethodDef> = methods.iter().copied().filter(|m| renamed_method(assembly, m)).collect();
    // The getters `get_X` with existing names: the field each only returns, the fields each reads.
    let mut returned: HashMap<u32, String> = HashMap::new();
    let mut readers: HashMap<u32, HashSet<String>> = HashMap::new();
    for method in methods.iter().filter(|m| !renamed_method(assembly, m)) {
        let Some(property) = method.name.strip_prefix("get_") else { continue };
        if let Some(field) = returned_field(analysis, method) {
            returned.insert(field, property.to_owned());
        }
        // A getter that only looks into a field of another type says nothing about what the field
        // holds: a list read by `get_Count` is no `_count` (#507).
        let returns = assembly.method_sig(method.token).map(|sig| sig.ret).unwrap_or_default();
        let holds = |field: u32| {
            assembly
                .fields
                .get(row_of(field).wrapping_sub(1) as usize)
                .is_some_and(|f| assembly.field_type(f) == returns)
        };
        for instruction in plain(analysis, method) {
            if let Some(field) =
                field_of(analysis, instruction, "ldfld").or_else(|| field_of(analysis, instruction, "ldsfld"))
            {
                let property = if holds(field) { property.to_owned() } else { String::new() };
                readers.entry(field).or_default().insert(property);
            }
        }
    }
    // Setters.
    for method in &renamed {
        if let Some(property) = stored_field(analysis, method).and_then(|field| returned.get(&field)) {
            names.insert(method.token, format!("set_{property}"));
        }
    }
    // Fields.
    let renamed_fields = ty.fields.clone().filter_map(|row| assembly.fields.get(row as usize - 1)).filter(|field| {
        hidden(assembly, field.flags, field.owner) && !special(&field.name) && field.flags & 0x0400 == 0
    });
    let mut field_names: HashMap<u32, Option<String>> = HashMap::new();
    for field in renamed_fields {
        let name = match (returned.get(&field.token), readers.get(&field.token)) {
            (Some(property), _) => Some(format!("<{property}>k__BackingField")),
            // An empty name stands for a getter of another type than the field.
            (None, Some(getters)) if getters.len() == 1 => {
                getters.iter().next().filter(|property| !property.is_empty()).map(|property| camel(property))
            }
            _ => None,
        };
        if let Some(name) = &name {
            names.insert(field.token, name.clone());
        }
        field_names.insert(field.token, name);
    }
    // One getter may read several fields: each keeps a name of its own.
    let is_field = |token: &u32| field_names.contains_key(token);
    let kept =
        ty.fields.clone().filter_map(|row| assembly.fields.get(row as usize - 1)).filter(|f| !is_field(&f.token));
    number(names, field_names.keys().copied().collect(), &kept.map(|field| field.name.as_str()).collect());
    for (token, name) in &mut field_names {
        *name = names.get(token).cloned();
    }
    // Event accessors: each add with the first remove over the same field.
    let mut removes: BTreeMap<u32, u32> = BTreeMap::new();
    let mut adds = Vec::new();
    for method in renamed.iter().filter(|m| !names.contains_key(&m.token)) {
        match accessor(analysis, method) {
            Some((field, true)) => adds.push((method, field)),
            Some((field, false)) => {
                removes.entry(field).or_insert(method.token);
            }
            None => {}
        }
    }
    let mut events = 0;
    for (add, field) in adds {
        let Some(remove) = removes.remove(&field) else { continue };
        // The field's generated name gives the property; a field kept as it is gives its own.
        let from_field = field_names.get(&field).map_or_else(
            || assembly.fields.get(row_of(field).wrapping_sub(1) as usize).map(|f| f.name.clone()),
            |generated| generated.as_deref().and_then(property_of),
        );
        let event = event_name(assembly, row_of(add.token)).or(from_field).unwrap_or_else(|| {
            events += 1;
            format!("{short}_e{}", events - 1)
        });
        names.insert(add.token, format!("add_{event}"));
        names.insert(remove, format!("remove_{event}"));
    }
    // Every other renamed method, in row order.
    let mut count = 0;
    for method in &renamed {
        if let std::collections::hash_map::Entry::Vacant(slot) = names.entry(method.token) {
            slot.insert(format!("{short}_m{count}"));
            count += 1;
        }
    }
    let tokens: Vec<u32> = renamed.iter().map(|method| method.token).collect();
    let kept = methods.iter().filter(|method| !tokens.contains(&method.token)).map(|method| method.name.as_str());
    number(names, tokens.clone(), &kept.collect());
}

#[cfg(test)]
mod tests {
    use super::number;
    use std::collections::{HashMap, HashSet};

    #[test]
    fn members_that_got_one_name_are_numbered_in_token_order() {
        let generated = [
            (7, "_level"),
            (3, "_level"),
            (5, "_label"),
            (9, "<Price>k__BackingField"),
            (8, "<Price>k__BackingField"),
            (4, "_size"),
        ];
        let mut names: HashMap<u32, String> = generated.iter().map(|&(token, name)| (token, name.to_owned())).collect();
        // `_level1` and `_size` are the names of members that keep theirs.
        number(&mut names, vec![3, 4, 5, 7, 8, 9], &HashSet::from(["_level1", "_size"]));
        let read = |token: u32| names[&token].as_str();
        assert_eq!([read(3), read(7)], ["_level2", "_level3"]);
        assert_eq!([read(8), read(9)], ["<Price1>k__BackingField", "<Price2>k__BackingField"]);
        assert_eq!([read(4), read(5)], ["_size1", "_label"]);
    }
}
