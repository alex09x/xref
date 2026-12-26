/*
 * XRef — the types of a .NET assembly with their fields, constants, properties and methods (#343)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! `classes` on a .NET assembly lists its `TypeDef` rows. A literal field (`const`, or a member of
//! an enum) prints with its value from the `Constant` table (#449).

use std::collections::HashMap;
use std::io::Write;

use super::assembly::Assembly;
use super::listing::{Names, declaration};
use super::tables::{PROPERTY, PROPERTY_MAP, row_of};
use crate::commands::Res;
use crate::pascal::cli::Show;

/// `full` without the parameters of generic types: `N.Outer.Inner` for `N.Outer<T>.Inner`. The
/// brackets in a name the compiler made (`<Main>d__0`) follow no letter.
fn plain(full: &str) -> String {
    let mut out = String::with_capacity(full.len());
    let mut depth = 0_usize;
    for c in full.chars() {
        match c {
            '<' if depth > 0 || out.ends_with(|last: char| last.is_alphanumeric() || last == '_') => depth += 1,
            '>' if depth > 0 => depth -= 1,
            _ if depth == 0 => out.push(c),
            _ => {}
        }
    }
    out
}

/// Whether the type `full` is called `name`: in full, or without its namespace and the types
/// around it; a generic type also without its parameters.
fn named(full: &str, name: &str) -> bool {
    let plain = plain(full);
    let short = plain.rsplit('.').next().unwrap_or(&plain);
    if full == name || plain == name || short == name {
        return true;
    }
    // `Map<K, V>` of `N.Map<K, V>`.
    self::plain(name) == short && full.strip_suffix(name).is_some_and(|scope| scope.ends_with('.'))
}

/// The words a type's flags give: its kind and modifiers.
fn type_kind(assembly: &Assembly, flags: u32, extends: u32) -> String {
    let base = if extends == 0 { String::new() } else { assembly.type_name(extends) };
    let kind = match () {
        () if flags & 0x20 != 0 => "interface",
        () if base == "System.Enum" => "enum",
        () if base == "System.ValueType" => "struct",
        () if base == "System.MulticastDelegate" => "delegate",
        () => "class",
    };
    // Abstract and sealed together is how C# compiles a static class.
    match (kind, flags & 0x80 != 0, flags & 0x100 != 0) {
        ("class", true, true) => "static class".to_owned(),
        ("class", true, false) => "abstract class".to_owned(),
        ("class", false, true) => "sealed class".to_owned(),
        (kind, ..) => kind.to_owned(),
    }
}

/// `xref classes`: the types whose name holds `pattern`, or has exactly that name with `exact`,
/// with what `show` asks for.
pub fn run(assembly: &Assembly, pattern: Option<&str>, exact: bool, show: Show, out: &mut dyn Write) -> Res {
    let mut count = 0;
    let constants = if show.fields { super::enums::constants(assembly) } else { HashMap::new() };
    let enums = if show.fields { super::enums::own(assembly) } else { HashMap::new() };
    let interfaces = super::slots::Interfaces::read(assembly);
    for ty in &assembly.types {
        let name = assembly.def_name(ty);
        let wanted = pattern.is_none_or(|pattern| if exact { named(&name, pattern) } else { name.contains(pattern) });
        if !wanted || name == "<Module>" {
            continue;
        }
        let kind = type_kind(assembly, ty.flags, ty.extends);
        // The base type and the interfaces, as C# lists them.
        let parents: Vec<String> = (Some(ty.extends).filter(|&base| base != 0).into_iter())
            .chain(interfaces.of(ty).iter().copied())
            .map(|token| super::slots::named_in(assembly, &ty.generic_params, token).0)
            .collect();
        let base = if parents.is_empty() { String::new() } else { format!(" : {}", parents.join(", ")) };
        writeln!(
            out,
            "{name}  {kind}{base}  token {:#010x}, {} fields, {} methods",
            ty.token,
            ty.fields.len(),
            ty.methods.len()
        )?;
        if show.fields {
            for field in ty.fields.clone().filter_map(|row| assembly.fields.get(row as usize - 1)) {
                let modifier = if field.flags & 0x10 != 0 { "static " } else { "" };
                // An enum's own members are of the enum type and have plain values.
                let ty = assembly.field_type(field);
                let members = enums.get(&ty).filter(|_| kind != "enum").map(|members| (&*ty, members));
                let value = constants
                    .get(&field.token)
                    .and_then(|&(kind, blob)| super::enums::constant_text(assembly, kind, blob, members))
                    .map_or_else(String::new, |value| format!(" = {value}"));
                let mark = super::generated::mark(assembly, field.token);
                writeln!(out, "  field {:#010x}  {modifier}{ty} {}{value}{mark}", field.token, field.name)?;
            }
        }
        if show.methods {
            for method in ty.methods.clone().filter_map(|row| assembly.methods.get(row as usize - 1)) {
                let names = Names::of(assembly, method);
                let at = method.body.as_ref().map_or_else(|| "-".repeat(10), |(va, _)| format!("{va:#x}"));
                let mark = super::generated::mark(assembly, method.token);
                writeln!(out, "  method {at}  {}{mark}", declaration(assembly, method, &names))?;
            }
        }
        if show.properties {
            for (name, ty) in type_properties(assembly, row_of(ty.token)) {
                writeln!(out, "  property {ty} {name}")?;
            }
        }
        count += 1;
    }
    writeln!(out, "{count} types")?;
    Ok(())
}

/// The properties of `TypeDef` row `row`: name and type.
fn type_properties(assembly: &Assembly, row: u32) -> Vec<(String, String)> {
    let t = &assembly.md.tables;
    let Some(map) = (1..=t.rows[PROPERTY_MAP]).find(|&map| t.get(PROPERTY_MAP, map, 0) == row) else {
        return Vec::new();
    };
    t.list(PROPERTY_MAP, map, 1, PROPERTY)
        .map(|property| {
            let name = assembly.md.heaps.string(t.get(PROPERTY, property, 1)).to_owned();
            let blob = assembly.md.heaps.blob(t.get(PROPERTY, property, 2));
            let ty =
                super::signature::Reader::new(blob, |inner| assembly.type_name(inner)).property().unwrap_or_default();
            (name, ty)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::named;

    #[test]
    fn a_type_answers_to_its_full_and_its_short_name() {
        for name in ["N.Outer<T>.Inner", "N.Outer.Inner", "Inner"] {
            assert!(named("N.Outer<T>.Inner", name), "{name}");
        }
        for name in ["Outer", "N.Outer", "Inn", "T"] {
            assert!(!named("N.Outer<T>.Inner", name), "{name}");
        }
        assert!(named("N.Map<K, List<V>>", "Map<K, List<V>>") && !named("N.Map<K, V>", "Map<T, V>"));
        assert!(named("N.Map<K, List<V>>", "Map") && named("N.Program.<Main>d__0", "<Main>d__0"));
    }
}
