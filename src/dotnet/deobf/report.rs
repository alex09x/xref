/*
 * XRef — what stats, refs, calls and callers say about an obfuscated assembly (#371)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! `stats` says when an assembly looks obfuscated and why: few user strings for many methods,
//! many delegate types or proxy stubs, a `<Module>` type with GUID-named fields, decryptor calls.
//! It then counts what xref resolved. `refs TEXT` finds decryptor calls by their decrypted text,
//! and `calls` and `callers` name a stub's target with a `/* via Stub */` note.

use std::io::Write;

use super::Analysis;
use crate::commands::Res;
use crate::dotnet::tables::row_of;

/// A method as C# names it at a call: `Stubs.P0` for `Xref.Obfuscated.Stubs::P0`.
pub fn short_method(analysis: &Analysis, token: u32) -> String {
    let full = analysis.assembly.method_name(token);
    let (owner, method) = full.rsplit_once("::").unwrap_or(("", &full));
    let plain = owner.find('<').map_or(owner, |at| &owner[..at]);
    let owner = plain.rfind('.').map_or(owner, |at| &owner[at + 1..]);
    if owner.is_empty() { method.to_owned() } else { format!("{owner}.{method}") }
}

/// The note a call resolved through the stub `stub` carries.
pub fn via(analysis: &Analysis, stub: u32) -> String {
    format!("/* via {} */", short_method(analysis, stub))
}

/// Whether a field name is a GUID, as obfuscators name the fields they add to `<Module>`.
fn guid_like(name: &str) -> bool {
    let plain = name.trim_start_matches('{').trim_end_matches('}');
    let hex = plain.chars().filter(char::is_ascii_hexdigit).count();
    let dashes = plain.chars().filter(|&c| c == '-').count();
    hex == 32 && (dashes == 0 || dashes == 4) && hex + dashes == plain.len()
}

/// How many fields of the `<Module>` type have GUID names.
pub(super) fn guid_fields(assembly: &crate::dotnet::assembly::Assembly) -> usize {
    assembly.types.first().filter(|ty| ty.name == "<Module>").map_or(0, |ty| {
        ty.fields.clone().filter_map(|row| assembly.fields.get(row as usize - 1)).filter(|f| guid_like(&f.name)).count()
    })
}

/// The signs of obfuscation the assembly shows: those only an obfuscator leaves, then those clean
/// code shows too. Empty when nothing says so.
pub fn reasons(analysis: &Analysis) -> Vec<String> {
    let assembly = analysis.assembly;
    let methods = assembly.bodies.len();
    let strings = assembly.md.heaps.user_string_entries().len();
    let delegate_types = assembly
        .types
        .iter()
        .filter(|ty| ty.extends != 0 && assembly.type_name(ty.extends) == "System.MulticastDelegate")
        .count();
    let guid_fields = guid_fields(assembly);
    let module_types = assembly.types.iter().filter(|ty| ty.name.starts_with("<Module>{")).count();
    let stubs = analysis.stubs.len() + analysis.dynamic.len();
    let through_fields = stubs - analysis.stubs.keys().filter(|stub| analysis.direct.contains(stub)).count();
    let mut reasons = Vec::new();
    if through_fields >= 3 {
        reasons.push(format!("{stubs} proxy stubs over {} delegate fields", analysis.delegates.len()));
    }
    if analysis.mapped > 0 {
        reasons.push(format!("{} delegate fields mapped at run time from a resource", analysis.mapped));
    }
    if guid_fields > 0 {
        reasons.push(format!("<Module> has {guid_fields} GUID-named fields"));
    }
    if module_types > 0 {
        reasons.push(format!("{module_types} <Module>{{GUID}} types"));
    }
    if analysis.few_strings() {
        reasons.push(format!("{strings} user strings for {methods} methods"));
    }
    if delegate_types >= 5 {
        reasons.push(format!("{delegate_types} delegate types defined"));
    }
    if through_fields < 3 && analysis.direct.len() >= 3 {
        reasons.push(format!("{} methods that only pass their arguments to another", analysis.direct.len()));
    }
    reasons
}

/// The `stats` lines on obfuscation.
pub fn stats(analysis: &Analysis, out: &mut dyn Write) -> Res {
    let mut reasons = reasons(analysis);
    let stubs = analysis.stubs.len() + analysis.dynamic.len();
    let decrypted = analysis.decrypted();
    if decrypted.len() >= 3 {
        reasons.push(format!("{} calls decrypt to strings", decrypted.len()));
    }
    let generated = analysis.assembly.renamed.len();
    if reasons.is_empty() {
        writeln!(out, "obfuscation: no signs")?;
    } else if analysis.obfuscated() || decrypted.len() >= 3 {
        writeln!(out, "obfuscation: looks obfuscated: {}", reasons.join("; "))?;
    } else {
        // Signs clean code shows too: nothing is renamed and no direct stub is followed.
        writeln!(out, "obfuscation: no sign only an obfuscator leaves; weaker signs: {}", reasons.join("; "))?;
    }
    if stubs + decrypted.len() + analysis.constants.len() + generated > 0 {
        let decryptors: std::collections::BTreeSet<u32> = decrypted.iter().map(|call| call.callee).collect();
        writeln!(
            out,
            "deobfuscation: {stubs} proxy stubs resolved, {} decryptor calls decrypted by {} decryptors, \
             {} constant static fields, {generated} generated names",
            decrypted.len(),
            decryptors.len(),
            analysis.constants.len()
        )?;
        if analysis.mapped + analysis.fields.len() > 0 {
            writeln!(
                out,
                "deobfuscation: {} delegate fields read from a resource map, {} constant struct fields",
                analysis.mapped,
                analysis.fields.len()
            )?;
        }
        if analysis.runtime_keys() > 0 {
            writeln!(
                out,
                "deobfuscation: {} keys read from objects a module initializer built",
                analysis.runtime_keys()
            )?;
        }
        write_left(analysis, out)?;
    }
    Ok(())
}

/// The most sites the `left` lines list.
const LEFT_SHOWN: usize = 20;

/// What the passes left, by reason, with the first sites: decryptor calls whose arguments do not
/// fold or that the evaluator could not run, and stub calls whose delegate is not bound.
fn write_left(analysis: &Analysis, out: &mut dyn Write) -> Res {
    let calls = analysis.decryptor_calls(analysis.known_fields());
    // A method counts as a decryptor when nearly all of its calls pass constants: one that takes
    // and returns the same kinds but is called with variable arguments is an ordinary method.
    // A call whose key reads a static field the evaluator could not settle counts as constant:
    // its key is one, only unknown to xref (#414).
    let blocked: std::collections::HashMap<(u32, u32), u32> = calls
        .iter()
        .filter(|call| call.args.is_none())
        .filter_map(|call| Some(((call.method, call.offset), analysis.blocking_field(call.method, call.offset)?)))
        .collect();
    let mut totals: std::collections::HashMap<u32, (usize, usize)> = std::collections::HashMap::new();
    for call in &calls {
        let entry = totals.entry(call.callee).or_default();
        entry.0 += 1;
        entry.1 += usize::from(call.args.is_some() || blocked.contains_key(&(call.method, call.offset)));
    }
    let decryptor =
        |callee: u32| totals.get(&callee).is_some_and(|&(all, constant)| constant >= 3 && constant * 10 >= all * 9);
    let mut left: Vec<(u32, u32, u32, &str, String)> = Vec::new();
    for call in calls.iter().filter(|call| decryptor(call.callee)) {
        let site = (call.method, call.offset, call.callee);
        match &call.args {
            None => match blocked.get(&(call.method, call.offset)) {
                Some(&field) => left.push((
                    site.0,
                    site.1,
                    site.2,
                    "decryptor call: its key reads a static field xref could not resolve",
                    format!(
                        "; {}: {}",
                        analysis.assembly.field_name(field),
                        analysis.unresolved.get(&field).copied().unwrap_or_default()
                    ),
                )),
                None => left.push((site.0, site.1, site.2, "decryptor call: its arguments do not fold", String::new())),
            },
            Some(args) if analysis.decrypt(call.callee, args).is_none() => {
                left.push((site.0, site.1, site.2, "decryptor call: the evaluator did not finish it", String::new()));
            }
            Some(_) => {}
        }
    }
    for (index, code) in analysis.code.iter().enumerate() {
        let row = index as u32 + 1;
        for instruction in code {
            if let ("call", crate::dotnet::il::Operand::Token(stub)) = (instruction.name, &instruction.operand)
                && analysis.dynamic.contains(stub)
                && analysis.forward_at(*stub, row, instruction.offset).is_none()
            {
                left.push((
                    row,
                    instruction.offset,
                    *stub,
                    "stub call: its delegate field is not bound",
                    String::new(),
                ));
            }
        }
    }
    if left.is_empty() {
        writeln!(out, "deobfuscation: nothing left")?;
        return Ok(());
    }
    let mut reasons: std::collections::BTreeMap<&str, usize> = std::collections::BTreeMap::new();
    for (_, _, _, reason, _) in &left {
        *reasons.entry(reason).or_default() += 1;
    }
    let counts: Vec<String> = reasons.iter().map(|(reason, count)| format!("{count} {reason}")).collect();
    writeln!(out, "deobfuscation: left: {}", counts.join("; "))?;
    let assembly = analysis.assembly;
    for (row, offset, callee, reason, detail) in left.iter().take(LEFT_SHOWN) {
        let Some(method) = assembly.methods.get(*row as usize - 1) else { continue };
        let Some((start, body)) = &method.body else { continue };
        let va = start + body.header_size as u64 + u64::from(*offset);
        writeln!(
            out,
            "  {va:#x}  in {}  {reason} ({}{detail})",
            assembly.method_name(method.token),
            short_method(analysis, *callee)
        )?;
    }
    if left.len() > LEFT_SHOWN {
        writeln!(out, "  ... {} more", left.len() - LEFT_SHOWN)?;
    }
    Ok(())
}

/// The stubs taking their delegate last that reach any of the methods `tokens` at some call.
pub fn delegate_stubs_to(analysis: &Analysis, tokens: &[u32]) -> Vec<u32> {
    let mut stubs: Vec<u32> = analysis
        .sites
        .iter()
        .filter_map(|(&(row, offset), _)| {
            let code = analysis.code(row);
            let call = code.iter().find(|instruction| instruction.offset == offset)?;
            let crate::dotnet::il::Operand::Token(stub) = call.operand else { return None };
            let (target, _) = analysis.forward_at(stub, row, offset)?;
            tokens.contains(&target).then_some(stub)
        })
        .collect();
    stubs.sort_unstable_by_key(|&stub| row_of(stub));
    stubs.dedup();
    stubs
}

/// `refs TEXT` over decrypted strings: the decryptor calls whose text holds `text`; their count.
pub fn decrypted_refs(
    analysis: &Analysis,
    text: &str,
    out: &mut dyn Write,
) -> Result<usize, Box<dyn std::error::Error>> {
    let assembly = analysis.assembly;
    let mut count = 0;
    for call in analysis.decrypted().iter().filter(|call| call.text.contains(text)) {
        let Some(method) = assembly.methods.get(call.method as usize - 1) else { continue };
        let Some((start, body)) = &method.body else { continue };
        let va = start + body.header_size as u64 + u64::from(call.offset);
        let args: Vec<String> = call.args.iter().map(|arg| arg.text()).collect();
        writeln!(
            out,
            "{va:#x}  in {start:#x} {}  call {}({}) /* decrypted {:?} */",
            assembly.method_name(method.token),
            assembly.method_name(call.callee),
            args.join(", "),
            call.text
        )?;
        count += 1;
    }
    Ok(count)
}

/// The stubs leading to any of the methods `tokens`.
pub fn stubs_to(analysis: &Analysis, tokens: &[u32]) -> Vec<u32> {
    let mut stubs: Vec<u32> = analysis
        .stubs
        .keys()
        .copied()
        .filter(|&stub| analysis.forward(stub).is_some_and(|(target, _)| tokens.contains(&target)))
        .collect();
    stubs.sort_unstable_by_key(|&stub| row_of(stub));
    stubs
}
