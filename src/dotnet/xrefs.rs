/*
 * XRef — cross-references in IL: refs over #US and names, callers and calls through tokens (#343)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! IL names what it uses by token: `ldstr` a user string, `call`, `callvirt`, `newobj`, `ldftn`
//! and `jmp` a `MethodDef`, `MemberRef` or `MethodSpec`, the field instructions a Field or `MemberRef`.
//! Finding the code that uses something is finding the instructions carrying its tokens.

// Metadata rows and indexes are at most 24 bits and IL offsets 32: the casts below keep them.
#![allow(clippy::cast_possible_truncation)]

use std::io::Write;

use rayon::prelude::*;

use super::assembly::{Assembly, MethodDef};
use super::deobf::tokens::own_member;
use super::deobf::{Analysis, report};
use super::il::{Instruction, Operand, decode};
use super::tables::{FIELD, MEMBER_REF, METHOD_DEF, METHOD_SPEC, row_of, table_of};
use crate::commands::Res;
use crate::image::Image;

/// One instruction of a method: its address and the method's row.
pub struct Site {
    pub va: u64,
    pub method: u32,
    pub instruction: Instruction,
}

/// The address of the first IL byte of a method.
pub fn code_va(method: &MethodDef) -> Option<u64> {
    method.body.as_ref().map(|(va, body)| va + body.header_size as u64)
}

/// The instructions of a method.
pub fn instructions(image: &Image, method: &MethodDef) -> Vec<Instruction> {
    method.body.as_ref().and_then(|(_, body)| image.data.get(body.code.clone())).map(decode).unwrap_or_default()
}

/// Every instruction `wanted` keeps, over all method bodies, in address order.
pub fn sites(image: &Image, assembly: &Assembly, wanted: impl Fn(&Instruction) -> bool + Sync) -> Vec<Site> {
    let mut sites: Vec<Site> = assembly
        .methods
        .par_iter()
        .enumerate()
        .flat_map_iter(|(index, method)| {
            let start = code_va(method).unwrap_or(0);
            instructions(image, method)
                .into_iter()
                .filter(|instruction| wanted(instruction))
                .map(move |instruction| Site {
                    va: start + u64::from(instruction.offset),
                    method: index as u32 + 1,
                    instruction,
                })
                .collect::<Vec<_>>()
        })
        .collect();
    sites.sort_by_key(|site| site.va);
    sites
}

/// Whether an instruction calls or takes the address of a method.
pub const fn is_call(instruction: &Instruction) -> bool {
    matches!(instruction.code, 0x27 | 0x28 | 0x29 | 0x6f | 0x73 | 0xfe06 | 0xfe07)
}

/// The `MemberRef` tokens naming the field or method `token` of this assembly: code names a member
/// of a generic type through one on each instance (`Box<int>::Restart`, #448).
fn instance_refs(assembly: &Assembly, token: u32) -> impl Iterator<Item = u32> {
    let t = &assembly.md.tables;
    let name = match table_of(token) {
        METHOD_DEF => assembly.method(token).map(|method| method.name.as_str()),
        FIELD => assembly.fields.get(row_of(token).wrapping_sub(1) as usize).map(|field| field.name.as_str()),
        _ => None,
    };
    // A generated name replaced the one the reference still spells.
    let spelled = assembly.obfuscated_name(token).or(name);
    (1..=t.rows[MEMBER_REF])
        .filter(move |&row| spelled.is_some_and(|name| assembly.md.heaps.string(t.get(MEMBER_REF, row, 1)) == name))
        .map(|row| (MEMBER_REF as u32) << 24 | row)
        .filter(move |&member| own_member(assembly, member) == token)
}

/// The tokens code uses for the method `token`: itself, its generic instantiations, the references
/// to it through an instance of its generic type and, for a `MemberRef`, the other `MemberRef`s
/// with the same parent, name and signature.
pub fn method_tokens(assembly: &Assembly, token: u32) -> Vec<u32> {
    let t = &assembly.md.tables;
    let mut tokens = vec![token];
    tokens.extend(instance_refs(assembly, token));
    if table_of(token) == MEMBER_REF {
        let key = |row: u32| {
            (t.get(MEMBER_REF, row, 0), t.get(MEMBER_REF, row, 1), assembly.md.heaps.blob(t.get(MEMBER_REF, row, 2)))
        };
        let wanted = key(row_of(token));
        tokens.extend(
            (1..=t.rows[MEMBER_REF])
                .filter(|&row| row != row_of(token) && key(row) == wanted)
                .map(|row| (MEMBER_REF as u32) << 24 | row),
        );
    }
    let originals = tokens.clone();
    tokens.extend(
        (1..=t.rows[METHOD_SPEC])
            .filter(|&row| originals.contains(&t.coded(METHOD_SPEC, row, 0)))
            .map(|row| (METHOD_SPEC as u32) << 24 | row),
    );
    tokens
}

/// The method tokens `spec` names: an address inside a method body, a token, or a name that a
/// method (`Type::Method`, or its end) or a referenced method has.
pub fn resolve(image: &Image, assembly: &Assembly, spec: &str) -> Result<Vec<u32>, String> {
    if let Some(value) = crate::cli::hex_address(spec) {
        let shared = assembly.methods_at(value);
        if !shared.is_empty() {
            return Ok(shared.iter().flat_map(|method| method_tokens(assembly, method.token)).collect());
        }
        let token = u32::try_from(value).unwrap_or(0);
        if matches!(table_of(token), METHOD_DEF | MEMBER_REF | METHOD_SPEC) && row_of(token) != 0 {
            return Ok(method_tokens(assembly, token));
        }
        return Err(format!("{spec}: no method body holds this address and it is no method token"));
    }
    let _ = image;
    let matches =
        |name: &str| name == spec || name.ends_with(&format!(".{spec}")) || name.ends_with(&format!("::{spec}"));
    let mut tokens: Vec<u32> = assembly
        .methods
        .iter()
        .filter(|method| matches(&assembly.method_name(method.token)))
        .map(|method| method.token)
        .collect();
    let t = &assembly.md.tables;
    tokens.extend(
        (1..=t.rows[MEMBER_REF])
            .map(|row| (MEMBER_REF as u32) << 24 | row)
            .filter(|&token| matches(&assembly.method_name(token))),
    );
    if tokens.is_empty() {
        return Err(format!("{spec}: no method of this name"));
    }
    let mut all: Vec<u32> = tokens.iter().flat_map(|&token| method_tokens(assembly, token)).collect();
    all.sort_unstable();
    all.dedup();
    Ok(all)
}

/// The text of a call target, with the address of its body when this assembly defines it.
pub fn target_text(assembly: &Assembly, token: u32) -> String {
    let name = assembly.method_name(token);
    let defined = match table_of(token) {
        METHOD_DEF => Some(token),
        METHOD_SPEC => Some(own_member(assembly, assembly.md.tables.coded(METHOD_SPEC, row_of(token), 0))),
        MEMBER_REF => Some(own_member(assembly, token)),
        _ => None,
    };
    match defined.and_then(|token| assembly.method(token)).and_then(|method| method.body.as_ref()) {
        Some((va, _)) => format!("{name} ({va:#x})"),
        None => name,
    }
}

/// `xref callers SPEC`: the instructions that call or take the address of the methods `spec` names.
pub fn callers(image: &Image, assembly: &Assembly, spec: &str, out: &mut dyn Write) -> Res {
    let tokens = resolve(image, assembly, spec)?;
    // The calls of stubs that reach the methods count as theirs, marked with the stub.
    let deobf = Analysis::new(image, assembly);
    let mut stubs = report::stubs_to(&deobf, &tokens);
    // A stub taking its delegate last reaches the methods only at some of its calls.
    let delegate_stubs = report::delegate_stubs_to(&deobf, &tokens);
    stubs.extend(&delegate_stubs);
    let found: Vec<Site> = sites(image, assembly, |instruction| {
        is_call(instruction)
            && matches!(instruction.operand, Operand::Token(token)
                if tokens.contains(&token) || (instruction.code == 0x28 && stubs.contains(&token)))
    })
    .into_iter()
    .filter(|site| match site.instruction.operand {
        Operand::Token(token) if delegate_stubs.contains(&token) && !tokens.contains(&token) => deobf
            .forward_at(token, site.method, site.instruction.offset)
            .is_some_and(|(target, _)| tokens.contains(&target)),
        _ => true,
    })
    .collect();
    write_callers(assembly, &deobf, &tokens, &found, out)?;
    writeln!(out, "{} callers", found.len())?;
    // The calls of the interface or base method that may reach it (#468).
    for (method, slot) in super::slots::through(assembly, &tokens) {
        // `call` and `ldftn` take the method they name; `callvirt` and `ldvirtftn` the object's own.
        let through = sites(image, assembly, |instruction| {
            matches!(instruction.name, "callvirt" | "ldvirtftn")
                && matches!(instruction.operand, Operand::Token(token)
                    if slot.tokens.contains(&token) && !tokens.contains(&token))
        });
        let another = if slot.how == "implements" { "implementation" } else { "override" };
        let name = assembly.method_name(method.token);
        let place = format!("through {}, which {name} {}", slot.name, slot.how);
        if through.is_empty() {
            writeln!(out, "{place}: 0 callers")?;
            continue;
        }
        writeln!(out, "{place} (a call may reach another {another}):")?;
        write_callers(assembly, &deobf, &slot.tokens, &through, out)?;
        writeln!(out, "{} callers", through.len())?;
    }
    Ok(())
}

/// A line for each call in `found` of the methods `tokens`, or of a stub that reaches one.
fn write_callers(
    assembly: &Assembly,
    deobf: &Analysis,
    tokens: &[u32],
    found: &[Site],
    out: &mut dyn Write,
) -> std::io::Result<()> {
    for site in found {
        let method = &assembly.methods[site.method as usize - 1];
        let _names = assembly.scope(method);
        let start = method.body.as_ref().map_or(0, |(va, _)| *va);
        let Operand::Token(token) = site.instruction.operand else { continue };
        let target = match deobf.forward_at(token, site.method, site.instruction.offset) {
            Some((target, stub)) if !tokens.contains(&token) => {
                format!("{} {}", assembly.method_name(target), report::via(deobf, stub))
            }
            _ => assembly.method_name(token),
        };
        writeln!(
            out,
            "{:#x}  in {start:#x} {}  {} {target}",
            site.va,
            assembly.method_name(method.token),
            site.instruction.name,
        )?;
    }
    Ok(())
}

/// `xref calls ADDR`: the calls of the method holding `va`, in code order.
pub fn calls(image: &Image, assembly: &Assembly, va: u64, out: &mut dyn Write) -> Res {
    // Methods that share a body make the same calls.
    let methods = assembly.methods_named(va);
    let method = *methods.first().ok_or_else(|| format!("{va:#x}: no method body holds this address"))?;
    let start = code_va(method).unwrap_or(0);
    let deobf = Analysis::new(image, assembly);
    let _names = assembly.scope(method);
    let mut count = 0;
    for instruction in instructions(image, method).iter().filter(|instruction| is_call(instruction)) {
        let Operand::Token(token) = instruction.operand else { continue };
        let target = match deobf.forward_at(token, row_of(method.token), instruction.offset) {
            _ if instruction.code == 0x29 => format!("(signature {token:#010x})"),
            Some((target, stub)) if instruction.code == 0x28 => {
                format!("{} {}", target_text(assembly, target), report::via(&deobf, stub))
            }
            _ => target_text(assembly, token),
        };
        writeln!(
            out,
            "{:#x}  IL_{:04x}  {} {target}",
            start + u64::from(instruction.offset),
            instruction.offset,
            instruction.name
        )?;
        count += 1;
    }
    writeln!(out, "{count} calls")?;
    Ok(())
}

/// `xref refs TARGET...`: user strings holding a text and the `ldstr` loading them, names holding
/// it, and the code using a method, field or type given by address or token.
pub fn refs(image: &Image, assembly: &Assembly, targets: &[String], out: &mut dyn Write) -> Res {
    let mut tokens = Vec::new();
    // Decryptor calls whose decrypted text holds a target, printed after the other hits.
    let deobf = Analysis::new(image, assembly);
    let mut decrypted = Vec::new();
    let mut decrypted_hits = 0;
    for target in targets {
        if crate::cli::hex_address(target).is_some() {
            if let Ok(found) = resolve(image, assembly, target) {
                tokens.extend(found);
            } else {
                let token = u32::try_from(crate::cli::hex_address(target).unwrap_or(0)).unwrap_or(0);
                tokens.push(token);
                tokens.extend(instance_refs(assembly, token));
            }
            continue;
        }
        let strings: Vec<(u32, String)> = assembly
            .md
            .heaps
            .user_string_entries()
            .into_iter()
            .filter(|(_, text)| text.contains(target.as_str()))
            .collect();
        let hits = report::decrypted_refs(&deobf, target, &mut decrypted)?;
        decrypted_hits += hits;
        if strings.is_empty() && hits == 0 {
            writeln!(out, "user string {target:?} not found")?;
        }
        for (index, text) in &strings {
            writeln!(out, "string {:#010x}  {text:?}", 0x7000_0000 | index)?;
            tokens.push(0x7000_0000 | index);
        }
        names(assembly, target, out)?;
    }
    tokens.retain(|&token| token != 0);
    let found = sites(
        image,
        assembly,
        |instruction| matches!(instruction.operand, Operand::Token(token) if tokens.contains(&token)),
    );
    for site in &found {
        let method = &assembly.methods[site.method as usize - 1];
        let _names = assembly.scope(method);
        let start = method.body.as_ref().map_or(0, |(va, _)| *va);
        let Operand::Token(token) = site.instruction.operand else { continue };
        writeln!(
            out,
            "{:#x}  in {start:#x} {}  {} {}",
            site.va,
            assembly.method_name(method.token),
            site.instruction.name,
            assembly.token_text(token)
        )?;
    }
    out.write_all(&decrypted)?;
    writeln!(out, "{} hits", found.len() + decrypted_hits)?;
    for (method, slot) in super::slots::through(assembly, &tokens) {
        let name = assembly.method_name(method.token);
        writeln!(out, "{name} {} {}: `callers` lists the calls through it", slot.how, slot.name)?;
    }
    Ok(())
}

/// The types, methods and fields whose names hold `text`.
fn names(assembly: &Assembly, text: &str, out: &mut dyn Write) -> Res {
    for ty in assembly.types.iter().filter(|ty| ty.name.contains(text) || ty.namespace.contains(text)) {
        writeln!(out, "type {:#010x}  {}", ty.token, assembly.def_name(ty))?;
    }
    for method in assembly.methods.iter().filter(|method| method.name.contains(text)) {
        let at = method.body.as_ref().map(|(va, _)| format!("  {va:#x}")).unwrap_or_default();
        writeln!(out, "method {:#010x}  {}{at}", method.token, assembly.method_name(method.token))?;
    }
    for field in assembly.fields.iter().filter(|field| field.name.contains(text)) {
        writeln!(out, "field {:#010x}  {}", field.token, assembly.field_name(field.token))?;
    }
    Ok(())
}
