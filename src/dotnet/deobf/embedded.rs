/*
 * XRef — assemblies a resolver loads from encrypted manifest resources, recovered statically (#412)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Some protectors move an app's own assemblies into encrypted manifest resources of the main
//! assembly and register a handler on `AppDomain.AssemblyResolve` that finds the resource by a
//! hashed name, decrypts and inflates it and calls `Assembly.Load(byte[])`. The handler is the
//! method whose delegate is passed to `add_AssemblyResolve`. For each assembly reference that is
//! not a framework assembly and has no file next to the main one, the evaluator calls the handler
//! with a `ResolveEventArgs` named by the reference, never the CLR, under its step budget, and
//! keeps the bytes the handler loads (`resolve`).

use std::path::Path;

use super::Analysis;
use super::cipher;
use super::eval::Machine;
use super::resolve::Capture;
use super::runtime::Value;
use crate::dotnet::assembly::Assembly;
use crate::dotnet::il::Operand;
use crate::dotnet::tables::{ASSEMBLY_REF, row_of};

/// The most instructions one handler run may take: decrypting an assembly of megabytes.
const RESOLVE_STEPS: u64 = 6_000_000_000;
/// The elements a handler run may allocate beyond the run-time budget.
const RESOLVE_ALLOCATION: usize = 512 << 20;

/// An assembly reference the handler was asked for.
pub struct Recovered {
    /// The reference's simple name.
    pub name: String,
    /// The resource the handler opened, when it got that far.
    pub resource: Option<String>,
    /// The assembly's bytes, or why there are none.
    pub bytes: Result<Vec<u8>, String>,
}

/// The handler and what it gave for each reference.
pub struct Embedded {
    pub handler: String,
    pub members: Vec<Recovered>,
}

/// The public key tokens of the framework's own assemblies, which no app packs.
const FRAMEWORK: [[u8; 8]; 6] = [
    [0xb0, 0x3f, 0x5f, 0x7f, 0x11, 0xd5, 0x0a, 0x3a],
    [0xb7, 0x7a, 0x5c, 0x56, 0x19, 0x34, 0xe0, 0x89],
    [0xcc, 0x7b, 0x13, 0xff, 0xcd, 0x2d, 0xdd, 0x51],
    [0x7c, 0xec, 0x85, 0xd7, 0xbe, 0xa7, 0x79, 0x8e],
    [0xad, 0xb9, 0x79, 0x38, 0x29, 0xdd, 0xae, 0x60],
    [0x31, 0xbf, 0x38, 0x56, 0xad, 0x36, 0x4e, 0x35],
];

/// The method whose delegate a call of `add_AssemblyResolve` registers.
fn handler(analysis: &Analysis) -> Option<u32> {
    let assembly = analysis.assembly;
    assembly.methods.iter().find_map(|method| {
        let code = analysis.code(row_of(method.token));
        let at = code.iter().position(|instruction| match (instruction.name, &instruction.operand) {
            ("call" | "callvirt", Operand::Token(token)) => {
                assembly.method_name(*token).ends_with("System.AppDomain::add_AssemblyResolve")
            }
            _ => false,
        })?;
        code[..at].iter().rev().find_map(|instruction| match (instruction.name, &instruction.operand) {
            ("ldftn" | "ldvirtftn", Operand::Token(token)) if assembly.method(*token).is_some() => Some(*token),
            _ => None,
        })
    })
}

/// The references to look up: (simple name, display name) of each that is not the framework's
/// and has no file next to the assembly at `location`.
fn references(assembly: &Assembly, location: Option<&Path>) -> Vec<(String, String)> {
    let t = &assembly.md.tables;
    let dir = location.and_then(Path::parent);
    (1..=t.rows[ASSEMBLY_REF])
        .filter_map(|row| {
            let name = assembly.md.heaps.string(t.get(ASSEMBLY_REF, row, 6)).to_owned();
            let key = assembly.md.heaps.blob(t.get(ASSEMBLY_REF, row, 5));
            // A full public key (flag 1) gives its token as the last 8 bytes of its SHA-1, reversed.
            let token: Option<[u8; 8]> = match key.len() {
                0 => None,
                8 => key.try_into().ok(),
                _ if t.get(ASSEMBLY_REF, row, 4) & 1 != 0 => {
                    let hash = cipher::sha1(key);
                    let mut token: [u8; 8] = hash[12..].try_into().ok()?;
                    token.reverse();
                    Some(token)
                }
                _ => None,
            };
            if token.is_some_and(|token| FRAMEWORK.contains(&token)) {
                return None;
            }
            if dir.is_some_and(|dir| ["dll", "exe"].iter().any(|ext| dir.join(format!("{name}.{ext}")).is_file())) {
                return None;
            }
            let version = [0, 1, 2, 3].map(|column| t.get(ASSEMBLY_REF, row, column).to_string()).join(".");
            let culture = match assembly.md.heaps.string(t.get(ASSEMBLY_REF, row, 7)) {
                "" => "neutral",
                culture => culture,
            };
            let token = token.map_or_else(|| "null".to_owned(), |token| format!("{:016x}", u64::from_be_bytes(token)));
            let display = format!("{name}, Version={version}, Culture={culture}, PublicKeyToken={token}");
            Some((name, display))
        })
        .collect()
}

/// The assemblies the `AssemblyResolve` handler loads, one run per reference (only the one named
/// `only`, when given); `None` when the assembly registers no handler.
pub fn recover(analysis: &Analysis, only: Option<&str>) -> Option<Embedded> {
    let assembly = analysis.assembly;
    let handler = handler(analysis)?;
    // The keys the module initializers leave in objects, which the handler reads too.
    analysis.runtime();
    // One machine for every reference, as the process the handler runs in: what the handler set
    // up for one (a decrypted string table, a cache) serves the next, also after a run that stopped.
    let mut kept: Option<Machine> = None;
    let wanted = |name: &str| {
        only.is_none_or(|only| {
            let plain = only.strip_suffix(".dll").or_else(|| only.strip_suffix(".exe")).unwrap_or(only);
            name.eq_ignore_ascii_case(only) || name.eq_ignore_ascii_case(plain)
        })
    };
    let members = references(assembly, assembly.location.as_deref())
        .into_iter()
        .filter(|(name, _)| wanted(name))
        .map(|(name, display)| {
            let machine = kept.get_or_insert_with(|| {
                let mut machine = Machine::runtime(analysis);
                // The object whose constructor registers a `ResourceResolve` handler, made at
                // start-up in the app.
                machine.register_resource_handler();
                machine
            });
            machine.steps = 0;
            machine.depth = 0;
            // A handler decrypts and decompresses assemblies of megabytes in IL, and a protector's
            // runtime asks the host what the evaluator need not answer exactly.
            machine.budget = RESOLVE_STEPS;
            machine.extra_allocation = RESOLVE_ALLOCATION;
            machine.lenient = true;
            let (capture, finished, stopped) = run(machine, handler, &display);
            let resource = capture.resource.as_ref().map(|(resource, _)| resource.clone());
            let bytes = match (capture.loaded, capture.resource) {
                (None, Some((resource, false))) if capture.unserved.is_some() => Err(format!(
                    "no resource {resource}: the ResourceResolve handler {} did not serve it (the run stopped in {stopped})",
                    capture.unserved.unwrap_or_default()
                )),
                (Some(bytes), _) if Assembly::parse(&bytes).is_some() => Ok(bytes),
                (Some(bytes), _) => Err(format!("the {} bytes loaded are not a .NET assembly", bytes.len())),
                (None, Some((resource, false))) => {
                    Err(format!("no resource {resource} (the run stopped in {stopped})"))
                }
                (None, _) if finished => Err("the handler returned without loading an assembly".to_owned()),
                (None, Some((resource, true))) => Err(format!("the evaluator stopped reading {resource}: {stopped}")),
                (None, None) => Err(format!("the evaluator stopped before the handler opened a resource: {stopped}")),
            };
            Recovered { name, resource, bytes }
        })
        .collect();
    Some(Embedded { handler: assembly.method_name(handler), members })
}

/// Call the handler for `display` on `machine`: what it reached, whether it returned, and where it
/// stopped when it did not.
fn run(machine: &mut Machine, handler: u32, display: &str) -> (Capture, bool, String) {
    let analysis = machine.analysis;
    machine.resolving = Some(Capture::default());
    let mut args = vec![Value::Null, Value::Str(display.to_owned())];
    let has_this = analysis.assembly.method_sig(handler).is_some_and(|sig| sig.has_this);
    if has_this && let Some(method) = analysis.assembly.method(handler) {
        // A lambda's closure: an object of its type with no fields set.
        machine.objects.push((method.owner, std::collections::HashMap::new()));
        args.insert(0, Value::Object(machine.objects.len() - 1));
    }
    let finished = machine.invoke(handler, args).is_some();
    let stopped = machine.stopped_at();
    (machine.resolving.take().unwrap_or_default(), finished, stopped)
}
