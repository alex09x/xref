/*
 * XRef — how listings mark the names xref generated for renamed members (#387)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A generated name prints plainly inside code. Where a member is listed or headed, it says the
//! name is generated and which obfuscated name it replaces: `generated (was NAME)` in `sym`,
//! `func` and `classes`, and one `generated names:` line in the header of `c`. `sym` finds a member
//! by either name.

// Metadata rows and indexes are at most 24 bits: the casts below keep them.
#![allow(clippy::cast_possible_truncation)]

use std::io::Write;

use super::assembly::{Assembly, MethodDef};
use super::deobf::tokens::own_member;
use super::il::{Instruction, Operand};
use super::listing::{Names, declaration};
use super::tables::{METHOD_SPEC, row_of, table_of};
use crate::commands::Res;

/// `  generated (was NAME)` for a member with a generated name, else nothing.
pub fn mark(assembly: &Assembly, token: u32) -> String {
    assembly.obfuscated_name(token).map(|name| format!("  generated (was {name})")).unwrap_or_default()
}

/// The `c` header line naming the generated names a method uses, its own first, with the
/// obfuscated name each replaces.
pub fn header(assembly: &Assembly, method: &MethodDef, code: &[Instruction]) -> Option<String> {
    let mut seen = Vec::new();
    let tokens = code.iter().filter_map(|instruction| match instruction.operand {
        // The definition behind a generic method or a member of a generic type (#464).
        Operand::Token(token) => {
            let spec = table_of(token) == METHOD_SPEC;
            let method = if spec { assembly.md.tables.coded(METHOD_SPEC, row_of(token), 0) } else { token };
            Some(own_member(assembly, method))
        }
        _ => None,
    });
    for token in std::iter::once(method.token).chain(tokens) {
        if assembly.obfuscated_name(token).is_some() && !seen.contains(&token) {
            seen.push(token);
        }
    }
    if seen.is_empty() {
        return None;
    }
    let entries: Vec<String> = seen
        .iter()
        .filter_map(|&token| {
            let was = assembly.obfuscated_name(token)?;
            let name = assembly.token_text(token);
            let short = name.rsplit_once("::").map_or(name.as_str(), |(_, member)| member);
            Some(format!("{short} (was {was})"))
        })
        .collect();
    Some(format!("generated names: {}", entries.join(", ")))
}

/// `Type::Name` with the obfuscated name of a member that has a generated one.
fn obfuscated_full(assembly: &Assembly, method: &MethodDef) -> Option<String> {
    let was = assembly.obfuscated_name(method.token)?;
    let owner = assembly.type_def(method.owner).map(|ty| assembly.def_name(ty)).unwrap_or_default();
    Some(format!("{owner}::{was}"))
}

/// `xref sym PATTERN` on an assembly: the methods whose name, generated or obfuscated, holds it.
pub fn sym(assembly: &Assembly, pattern: &str, out: &mut dyn Write) -> Res {
    let mut count = 0;
    for method in &assembly.methods {
        let name = assembly.method_name(method.token);
        if !name.contains(pattern) && !obfuscated_full(assembly, method).is_some_and(|was| was.contains(pattern)) {
            continue;
        }
        let names = Names::of(assembly, method);
        let va = method.body.as_ref().map(|(va, _)| *va);
        let native = assembly.native_va(row_of(method.token));
        let decl = declaration(assembly, method, &names);
        let at = va.map_or_else(|| "-".repeat(10), |va| format!("{va:#x}"));
        let native = native.map(|va| format!("  native {va:#x}")).unwrap_or_default();
        writeln!(out, "{at}  {name}  {decl}{native}{}", mark(assembly, method.token))?;
        count += 1;
    }
    // The generic instantiations ReadyToRun compiled, by their native addresses.
    if let Some(r2r) = &assembly.r2r {
        let base = assembly.layout.base;
        for instance in &r2r.instances {
            let name = assembly.instance_name(instance);
            if let Some((begin, _)) = r2r.functions.get(instance.function)
                && name.contains(pattern)
            {
                writeln!(out, "{:#x}  {name}  (ReadyToRun instantiation)", base + u64::from(*begin))?;
                count += 1;
            }
        }
    }
    writeln!(out, "{count} symbols")?;
    Ok(())
}
