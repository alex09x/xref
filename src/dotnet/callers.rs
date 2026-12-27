/*
 * xref — Ultra blazing fast cross-references of an x86-64 ELF binary
 * Copyright (c) 2026 Alexander Panasenko
 *
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! `xref callers SPEC`: the calls of a method, of the stubs that reach it, and of the interface or
//! base methods through which a call may reach it (#468).

use std::io::Write;

use super::assembly::Assembly;
use super::deobf::{Analysis, report};
use super::il::{Instruction, Operand};
use super::xrefs::{Site, is_call, resolve, sites};
use crate::commands::Res;
use crate::image::Image;

/// The instructions that `wanted` keeps among those naming `tokens`, and the calls of the stubs
/// that reach one of `tokens`.
fn calls_of(
    image: &Image,
    assembly: &Assembly,
    deobf: &Analysis,
    tokens: &[u32],
    wanted: impl Fn(&Instruction) -> bool + Sync,
) -> Vec<Site> {
    // The calls of stubs that reach the methods count as theirs, marked with the stub.
    let mut stubs = report::stubs_to(deobf, tokens);
    // A stub taking its delegate last reaches the methods only at some of its calls.
    let delegate_stubs = report::delegate_stubs_to(deobf, tokens);
    stubs.extend(&delegate_stubs);
    sites(image, assembly, |instruction| {
        matches!(instruction.operand, Operand::Token(token)
            if (tokens.contains(&token) && wanted(instruction))
                || (instruction.code == 0x28 && stubs.contains(&token) && !tokens.contains(&token)))
    })
    .into_iter()
    .filter(|site| match site.instruction.operand {
        Operand::Token(token) if delegate_stubs.contains(&token) && !tokens.contains(&token) => deobf
            .forward_at(token, site.method, site.instruction.offset)
            .is_some_and(|(target, _)| tokens.contains(&target)),
        _ => true,
    })
    .collect()
}

/// `xref callers SPEC`: the instructions that call or take the address of the methods `spec` names.
pub fn callers(image: &Image, assembly: &Assembly, spec: &str, out: &mut dyn Write) -> Res {
    let tokens = resolve(image, assembly, spec)?;
    let deobf = Analysis::new(image, assembly);
    let found = calls_of(image, assembly, &deobf, &tokens, is_call);
    write_callers(assembly, &deobf, &tokens, &found, out)?;
    writeln!(out, "{} callers", found.len())?;
    // The calls of the interface or base method that may reach it (#468).
    let slots = super::slots::through(assembly, &tokens);
    // A method of another assembly may be called from there (#513).
    let shown: Vec<String> = slots.iter().map(|(_, slot)| slot.name.clone()).collect();
    let notes = super::foreign::notes(assembly, &tokens, &shown);
    for (method, slot) in slots {
        // `call` and `ldftn` take the method they name; `callvirt` and `ldvirtftn` the object's own.
        // A stub's delegate made from a virtual method calls the object's own too (#508).
        let through = calls_of(image, assembly, &deobf, &slot.tokens, |instruction| {
            matches!(instruction.name, "callvirt" | "ldvirtftn")
                && matches!(instruction.operand, Operand::Token(token) if !tokens.contains(&token))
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
    for line in notes {
        writeln!(out, "{line}")?;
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
