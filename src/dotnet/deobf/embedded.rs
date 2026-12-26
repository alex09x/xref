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
//! keeps the bytes the handler loads (`resolve`). An assembly it gave may reference others that
//! only it uses: the handler is asked for those too.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use super::Analysis;
use super::cipher;
use super::eval::Machine;
use super::resolve::Capture;
use super::runtime::Value;
use crate::dotnet::assembly::Assembly;
use crate::dotnet::il::Operand;
use crate::dotnet::tables::{ASSEMBLY_REF, row_of};
use crate::notice::Notice;
use crate::recovered_cache::{Kept, digest};

/// The most instructions one handler run may take: decrypting an assembly of megabytes.
const RESOLVE_STEPS: u64 = 6_000_000_000;
/// The most assemblies asked for because an embedded one references them.
const MOST_REFERENCED: usize = 4096;
/// Why there is no assembly when the handler has none of that name.
const NOT_LOADED: &str = "the handler returned without loading an assembly";
/// The elements a handler run may allocate beyond the run-time budget.
const RESOLVE_ALLOCATION: usize = 512 << 20;

/// An assembly reference the handler was asked for.
pub struct Recovered {
    /// The reference's simple name, and its full one with version, culture and key.
    pub name: String,
    pub display: String,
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
            if dir.is_some_and(|dir| beside(dir, &name).is_some()) {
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

/// The file of the assembly `name` in `dir`: the CLR loads it from there and asks no handler.
pub fn beside(dir: &Path, name: &str) -> Option<PathBuf> {
    ["dll", "exe"].iter().map(|extension| dir.join(format!("{name}.{extension}"))).find(|file| file.is_file())
}

/// The name of the assembly a target `FILE!NAME` asks for: `NAME` without `.dll` or `.exe`.
pub fn plain_name(name: &str) -> &str {
    name.strip_suffix(".dll").or_else(|| name.strip_suffix(".exe")).unwrap_or(name)
}

/// The assemblies the `AssemblyResolve` handler loads, one run per reference of the assembly and of
/// those it embeds (only the one named `only`, when given); `None` when the assembly registers no
/// handler. What was kept from an
/// earlier command is not run again (#439).
pub fn recover(analysis: &Analysis, only: Option<&str>) -> Option<Embedded> {
    let assembly = analysis.assembly;
    let handler = handler(analysis)?;
    let kept = Kept::of(&assembly.digest.unwrap_or_else(|| digest(&analysis.image.data)));
    let references = references(assembly, assembly.location.as_deref());
    // Two references of one name differ in their versions, which an entry does not tell apart.
    let cache = |name: &str| {
        let same = references.iter().filter(|(other, _)| other.eq_ignore_ascii_case(name)).count();
        kept.as_ref().filter(|_| same <= 1)
    };
    let is_only = |name: &str| {
        only.is_none_or(|only| name.eq_ignore_ascii_case(only) || name.eq_ignore_ascii_case(plain_name(only)))
    };
    let mut runs = Runs { analysis, handler, machine: None, steps: 0 };
    let ask = |runs: &mut Runs<'_, '_>, name: &str, display: &str, all: bool| {
        let cache = cache(name);
        let known = cache.and_then(|kept| Recovered::kept(kept, name, all));
        known.filter(|known| known.display == display).unwrap_or_else(|| {
            let found = runs.recover(name, display, RESOLVE_STEPS);
            if let Some(kept) = cache {
                found.keep(kept, all);
            }
            found
        })
    };
    let (mut asked, others): (Vec<_>, Vec<_>) = references.iter().partition(|(name, _)| is_only(name));
    // One the assembly does not reference itself: an embedded one may.
    let indirect = only.is_some() && asked.is_empty();
    if indirect {
        asked = references.iter().collect();
    }
    let mut members: Vec<Recovered> =
        asked.into_iter().map(|(name, display)| ask(&mut runs, name, display, only.is_none())).collect();
    if only.is_none() || indirect {
        let recovered = members.iter().filter(|member| member.bytes.is_ok());
        let mut seen: HashSet<String> = recovered.map(|member| member.name.to_ascii_lowercase()).collect();
        let mut tried: HashSet<String> = references.iter().map(|(_, display)| display.clone()).collect();
        let mut failed: Option<Recovered> = None;
        let mut at = 0;
        let most = tried.len() + MOST_REFERENCED;
        while let Some(member) = members.get(at) {
            at += 1;
            let Some(inner) = member.bytes.as_ref().ok().and_then(|bytes| Assembly::parse(bytes)) else { continue };
            for (name, display) in self::references(&inner, assembly.location.as_deref()) {
                // A member opens by its simple name: one version of each is enough.
                if seen.contains(&name.to_ascii_lowercase()) || tried.len() >= most || !tried.insert(display.clone()) {
                    continue;
                }
                let found = ask(&mut runs, &name, &display, only.is_none());
                if found.bytes.is_ok() {
                    seen.insert(name.to_ascii_lowercase());
                }
                if indirect && is_only(&name) {
                    if found.bytes.is_ok() {
                        return Some(Embedded { handler: assembly.method_name(handler), members: vec![found] });
                    }
                    // Another assembly may reference a version that is there.
                    failed = failed.or(Some(found));
                    continue;
                }
                // A library may reference what the app does not ship.
                let absent = |reason: &String| reason == NOT_LOADED || reason.starts_with("no resource ");
                if !found.bytes.as_ref().is_err_and(absent) {
                    members.push(found);
                }
            }
        }
        if indirect {
            return Some(Embedded { handler: assembly.method_name(handler), members: failed.into_iter().collect() });
        }
    }
    // Setting the handler up is most of a run: the other references take little more now, and
    // each is a full run for the command that asks for it later.
    let mut left = runs.steps / 2;
    for (name, display) in others {
        let Some(kept) = cache(name).filter(|_| left > 0) else { continue };
        let before = runs.steps;
        let found = runs.recover(name, display, left);
        // One that stopped may have run out of what these runs share: it is not kept as an answer.
        if found.bytes.is_ok() {
            found.keep(kept, false);
        }
        left = left.saturating_sub(runs.steps - before);
    }
    Some(Embedded { handler: assembly.method_name(handler), members })
}

/// The runs of the handler, on one machine for every reference, as the process the handler runs
/// in: what the handler set up for one (a decrypted string table, a cache) serves the next, also
/// after a run that stopped.
struct Runs<'a, 'b> {
    analysis: &'b Analysis<'a>,
    handler: u32,
    /// The machine, made for the first run, and the line that says it is at work.
    machine: Option<(Machine<'a, 'b>, Notice)>,
    /// The instructions the runs took.
    steps: u64,
}

impl Runs<'_, '_> {
    /// What the handler loads for the reference `display`, under a budget of `steps` instructions.
    fn recover(&mut self, name: &str, display: &str, steps: u64) -> Recovered {
        let analysis = self.analysis;
        let (machine, _) = self.machine.get_or_insert_with(|| {
            let notice = Notice::after_a_second(format!(
                "running the AssemblyResolve handler of {} in the IL evaluator to recover the assemblies it packs",
                analysis.assembly.name
            ));
            // The keys the module initializers leave in objects, which the handler reads too.
            analysis.runtime();
            let mut machine = Machine::runtime(analysis);
            // The object whose constructor registers a `ResourceResolve` handler, made at
            // start-up in the app.
            machine.register_resource_handler();
            (machine, notice)
        });
        machine.steps = 0;
        machine.depth = 0;
        // A handler decrypts and decompresses assemblies of megabytes in IL, and a protector's
        // runtime asks the host what the evaluator need not answer exactly.
        machine.budget = steps;
        machine.extra_allocation = RESOLVE_ALLOCATION;
        machine.lenient = true;
        let (capture, finished, stopped) = run(machine, self.handler, display);
        self.steps += machine.steps;
        let resource = capture.resource.as_ref().map(|(resource, _)| resource.clone());
        let bytes = match (capture.loaded, capture.resource) {
            (None, Some((resource, false))) if capture.unserved.is_some() => Err(format!(
                "no resource {resource}: the ResourceResolve handler {} did not serve it (the run stopped in {stopped})",
                capture.unserved.unwrap_or_default()
            )),
            (Some(bytes), _) if Assembly::parse(&bytes).is_some() => Ok(bytes),
            (Some(bytes), _) => Err(format!("the {} bytes loaded are not a .NET assembly", bytes.len())),
            (None, Some((resource, false))) => Err(format!("no resource {resource} (the run stopped in {stopped})")),
            (None, _) if finished => Err(NOT_LOADED.to_owned()),
            (None, Some((resource, true))) => Err(format!("the evaluator stopped reading {resource}: {stopped}")),
            (None, None) => Err(format!("the evaluator stopped before the handler opened a resource: {stopped}")),
        };
        Recovered { name: name.to_owned(), display: display.to_owned(), resource, bytes }
    }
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
        machine.objects.push((method.owner, super::tokens::TokenMap::default()));
        args.insert(0, Value::Object(machine.objects.len() - 1));
    }
    let finished = machine.invoke(handler, args).is_some();
    let stopped = machine.stopped_at();
    (machine.resolving.take().unwrap_or_default(), finished, stopped)
}
