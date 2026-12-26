/*
 * XRef — `xref c` on a .NET method: the IL evaluation stack lifted into pseudo-C# (#343)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! IL computes on an evaluation stack. Walking a method's instructions with a stack of
//! expressions instead of values turns loads into operands, operators into expressions, and the
//! instructions that store, call for effect, branch or return into statements. Starting with
//! v0.13.1 the statements form basic blocks that `crate::cfg` structures into `if`/`else`,
//! loops and `switch` (see `flow`), and `idioms` reads `for` and `foreach` loops back. Starting
//! with v0.13.3 the `MoveNext` of an iterator's state machine reads as the iterator, with
//! `yield return` (see `iterator`), and the `MoveNext` of an async method's state machine reads
//! as the async method, with `await` (see `async_machine`). A value still on the stack where control flow joins is kept
//! in one `tN` temporary assigned on each incoming edge. Try blocks print around their handlers,
//! with the code inside each structured.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::Write;
use std::path::Path;
use std::time::{Duration, Instant};

use rayon::prelude::*;

use super::assembly::Assembly;
use super::deobf::Analysis;
use super::deobf::effects::Place;
use super::deobf::fold::ldc_text;
use super::il::{Instruction, Operand};
use super::listing::{Names, declaration};
use super::xrefs::instructions;
use crate::commands::Res;
use crate::image::Image;

mod async_machine;
mod calls;
mod conditions;
mod flow;
mod idioms;
mod iterator;
mod joins;
mod literals;
mod loops;
mod names;
mod ops;
mod order;
mod temps;

/// The lifter's state for one method.
struct Lifter<'a> {
    assembly: &'a Assembly,
    /// What the assembly's obfuscation hides: constants, stubs and decryptors.
    deobf: &'a Analysis<'a>,
    /// The token of the method being lifted.
    current: u32,
    names: Names,
    stack: Vec<order::Value>,
    /// What the current instruction reads, stores and calls, with what it popped.
    uses: order::Uses,
    /// The new objects other code may know, by temporary.
    shared: HashSet<usize>,
    /// The names of the cases of each `switch` on an enum.
    switches: Vec<literals::CaseNames>,
    /// How many values were duplicated.
    twins: usize,
    /// The name of the next instruction.
    next: &'static str,
    /// The declared types of the temporaries that keep a variable's value.
    temp_types: HashMap<String, String>,
    out: Vec<String>,
    temps: usize,
    /// The stack a block is entered with: the values a single predecessor falls through with, or
    /// the temporaries every incoming edge assigns.
    entry: HashMap<u32, Vec<order::Value>>,
    /// The values each edge into a join hands over, by stack slot and text, from a first pass.
    seen: HashMap<u32, Vec<BTreeMap<String, order::Value>>>,
    /// The join slots every edge fills with the same plain name, which need no temporary.
    same: HashMap<u32, Vec<Option<order::Value>>>,
    /// The IL offset of the instruction with a token being lifted, which a call site's stub
    /// target depends on.
    offset: u32,
    /// The last static field loaded (or its address), with the text pushed for it, so that a
    /// struct field read from it may fold to its constant.
    last_static: Option<(u32, String)>,
    /// What the fields of an iterator's state machine read from `this` read as, by token.
    fields: HashMap<u32, String>,
}

/// One method of `c --out`: where it starts, its text and how long it took, or why it failed.
type Rendered = Result<(u64, Vec<u8>, Duration), String>;

/// `xref c ADDR...` on an assembly: each method holding an address as pseudo-C#, with what the
/// obfuscation hides read once for all of them (#371). With `dir`, each method goes to
/// `<dir>/<start>.cs`, lifted in parallel, and a line per file says its path, size and time.
pub fn methods(image: &Image, assembly: &Assembly, addrs: &[u64], dir: Option<&Path>, out: &mut dyn Write) -> Res {
    let deobf = Analysis::new(image, assembly);
    let Some(dir) = dir else {
        return addrs.iter().try_for_each(|&va| c(image, assembly, &deobf, va, out));
    };
    // The run-time pass runs once, before the methods that read its keys and texts.
    deobf.decrypted();
    let rendered: Vec<Rendered> = addrs
        .par_iter()
        .map(|&va| {
            let started = Instant::now();
            let start = assembly.method_at(va).and_then(|method| method.body.as_ref()).map_or(va, |(start, _)| *start);
            let mut text = Vec::new();
            c(image, assembly, &deobf, va, &mut text).map_err(|error| error.to_string())?;
            Ok((start, text, started.elapsed()))
        })
        .collect();
    std::fs::create_dir_all(dir)?;
    for item in rendered {
        let (start, text, elapsed) = item?;
        let path = dir.join(format!("{start:#x}.cs"));
        std::fs::write(&path, &text)?;
        writeln!(out, "{}  {} bytes  {elapsed:.1?}", path.display(), text.len())?;
    }
    Ok(())
}

/// The method holding `va` as pseudo-C#, read with `deobf`.
pub fn c(image: &Image, assembly: &Assembly, deobf: &Analysis, va: u64, out: &mut dyn Write) -> Res {
    let method = assembly.method_at(va).ok_or_else(|| format!("{va:#x}: no method body holds this address"))?;
    let Some((start, body)) = &method.body else { return Ok(()) };
    let names = Names::of(assembly, method);
    writeln!(out, "/*")?;
    writeln!(out, " * {}  {start:#x}  token {:#010x}", assembly.method_name(method.token), method.token)?;
    if let Some((file, line)) =
        assembly.pdb.as_ref().and_then(|pdb| pdb.first_line(super::tables::row_of(method.token)))
    {
        writeln!(out, " *   source: {file}:{line} (portable PDB)")?;
    }
    let code = instructions(image, method);
    if let Some(line) = super::generated::header(assembly, method, &code) {
        writeln!(out, " *   {line}")?;
    }
    let taken: Vec<String> = names.args.iter().chain(&names.locals).cloned().collect();
    let machine = iterator::rewrite(assembly, method, &code, &body.clauses, &taken);
    if let Some(machine) = &machine {
        writeln!(out, " *   iterator: the state machine of {}, read back as yield return", machine.name)?;
    }
    let awaited = async_machine::rewrite(assembly, method, &code, &body.clauses, &taken);
    if let Some(awaited) = &awaited {
        writeln!(out, " *   async: the state machine of {}, read back with await", awaited.name)?;
    } else if let Some(name) = async_machine::machine_of(assembly, method) {
        writeln!(out, " *   async: the state machine of {name}, not read back (its shape is not one this reads)")?;
    } else if let Some(line) = async_machine::kickoff(assembly, &code) {
        writeln!(out, " *   {line}")?;
    }
    writeln!(out, " */")?;
    writeln!(out, "{}", declaration(assembly, method, &names))?;
    writeln!(out, "{{")?;
    if let Some((shape, reason)) =
        assembly.body_stubs.as_ref().and_then(|stubs| stubs.of(super::tables::row_of(method.token)))
    {
        // A stub of a body restored at run time is no code of the method (#413).
        writeln!(out, "    // stub body ({shape}), not the method's code: {reason}")?;
        writeln!(out, "}}")?;
        return Ok(());
    }
    for (slot, ty) in names.local_types.iter().enumerate() {
        let hidden =
            machine.as_ref().map(|machine| &machine.hidden).or_else(|| awaited.as_ref().map(|awaited| &awaited.hidden));
        if !hidden.is_some_and(|hidden| hidden.contains(&slot)) {
            writeln!(out, "    {ty} {};", names.local(slot))?;
        }
    }
    let (code, clauses, fields) = match (machine, awaited) {
        (Some(machine), _) => (machine.code, body.clauses.clone(), machine.fields),
        (None, Some(awaited)) => (awaited.code, awaited.clauses, awaited.fields),
        (None, None) => (code, body.clauses.clone(), HashMap::new()),
    };
    let mut lifter = Lifter {
        assembly,
        deobf,
        current: method.token,
        names,
        stack: Vec::new(),
        uses: order::Uses::default(),
        shared: HashSet::new(),
        switches: Vec::new(),
        twins: 0,
        next: "",
        temp_types: HashMap::new(),
        out: Vec::new(),
        temps: 0,
        entry: HashMap::new(),
        seen: HashMap::new(),
        same: HashMap::new(),
        offset: 0,
        last_static: None,
        fields,
    };
    let lines = lifter.lift_body(&code, &clauses);
    let mut lines = idioms::finish(lines, &lifter.switches);
    // A void method's closing `return;` says nothing, nor does an iterator's closing `yield break;`.
    if lines.last().is_some_and(|line| line == "    return;" || line == "    yield break;") {
        lines.pop();
    }
    for line in lines {
        writeln!(out, "{line}")?;
    }
    writeln!(out, "}}")?;
    Ok(())
}

impl Lifter<'_> {
    /// Print a statement, after the values on the stack it would change went into temporaries.
    fn push_line(&mut self, indent: usize, text: &str) {
        self.settle(indent);
        self.out.push(format!("{}{text}", "    ".repeat(indent)));
    }

    /// Push the argument or local `place`, printed as `name`.
    fn load(&mut self, place: Place, name: String) {
        // `this` never changes.
        if name != "this" {
            self.reads(&[place]);
        }
        let source = match place {
            Place::Arg(index) => order::Source::Arg(index),
            Place::Local(index) => order::Source::Local(index),
            _ => return self.push(name),
        };
        self.push_from(name, source);
    }

    /// Lift one instruction that does not end a basic block (`flow` lifts those).
    fn step(&mut self, indent: usize, instruction: &Instruction) {
        let name = instruction.name;
        let assembly = self.assembly;
        self.uses = order::Uses::default();
        match (&instruction.operand, name) {
            (_, "nop" | "break" | "volatile." | "tail." | "readonly." | "unaligned." | "no." | "constrained.") => {}
            (_, iterator::YIELD_RETURN) => self.yield_return(indent),
            (_, async_machine::AWAIT | async_machine::AWAIT_VOID) => {
                self.await_value(indent, name == async_machine::AWAIT_VOID);
            }
            (_, async_machine::RETURN) => self.async_return(indent),
            (Operand::None, _) if name.starts_with("ldarg.") => {
                let index = short_index(name);
                self.load(Place::Arg(index), self.names.arg(index));
            }
            (Operand::None, _) if name.starts_with("ldloc.") => {
                let index = short_index(name);
                self.load(Place::Local(index), self.names.local(index));
            }
            (Operand::None, _) if name.starts_with("stloc.") => self.store_local(indent, short_index(name)),
            (Operand::Var(index), "ldarg.s" | "ldarg") => {
                let index = usize::from(*index);
                self.load(Place::Arg(index), self.names.arg(index));
            }
            (Operand::Var(index), "ldarga.s" | "ldarga") => {
                let index = usize::from(*index);
                self.push_ref(&self.names.arg(index), vec![Place::Arg(index)]);
            }
            (Operand::Var(index), "starg.s" | "starg") => {
                let order::Value { text, twin, .. } = self.pop_value();
                let index = usize::from(*index);
                let value = match self.arg_type(index) {
                    Some(ty) => self.typed(&ty, text),
                    None => text,
                };
                self.store(indent, Place::Arg(index), &self.names.arg(index), &value, twin);
            }
            (Operand::Var(index), "ldloc.s" | "ldloc") => {
                let index = usize::from(*index);
                self.load(Place::Local(index), self.names.local(index));
            }
            (Operand::Var(index), "ldloca.s" | "ldloca") => {
                let index = usize::from(*index);
                self.push_ref(&self.names.local(index), vec![Place::Local(index)]);
            }
            (Operand::Var(index), "stloc.s" | "stloc") => self.store_local(indent, usize::from(*index)),
            (_, "ldnull") => self.push("null".to_owned()),
            (_, "arglist") => self.push("__arglist".to_owned()),
            (_, "refanytype") => {
                let value = self.pop();
                self.push(format!("__reftype({value})"));
            }
            (_, "cpblk" | "initblk") => {
                let [target, source, size]: [String; 3] = self.pop_n(3).try_into().unwrap_or_default();
                let call = if name == "cpblk" { "Unsafe.CopyBlock" } else { "Unsafe.InitBlock" };
                self.writes(&[Place::Memory]);
                self.push_line(indent, &format!("{call}({target}, {source}, {size});"));
            }
            (Operand::None, _) if name.starts_with("ldc.i4.") => {
                let value = if name == "ldc.i4.m1" { -1 } else { i64::try_from(short_index(name)).unwrap_or(0) };
                self.push(value.to_string());
            }
            (Operand::Int(value), _) if name.starts_with("ldc.") => self.push(ldc_text(name, *value)),
            (Operand::Float(value), _) => self.push(format!("{value:?}")),
            (Operand::Token(token), "ldstr") => self.push(assembly.token_text(*token)),
            (_, "dup") => self.duplicate(indent),
            (_, "pop") => {
                // A dropped name or constant (an unused caught exception) does nothing.
                let value = self.pop();
                if !is_simple(&value) {
                    self.push_line(indent, &format!("{value};"));
                }
            }
            (Operand::Token(token), _) if self.fields.contains_key(token) => {
                self.iterator_field(indent, instruction, *token);
            }
            (Operand::Token(token), _) => self.token(indent, instruction, *token),
            (Operand::None, _) => self.operator(indent, name),
            _ => self.push_line(indent, &format!("/* {name} */")),
        }
    }

    fn store_local(&mut self, indent: usize, slot: usize) {
        let order::Value { text, twin, .. } = self.pop_value();
        let value = self.local_typed(slot, text);
        self.store(indent, Place::Local(slot), &self.names.local(slot), &value, twin);
    }

    /// `dup`: a plain value or an address computed without a call is repeated; anything else goes
    /// into a temporary first. The value of a property goes to the variable that takes a copy next.
    fn duplicate(&mut self, indent: usize) {
        let value = self.pop_value();
        let stored = self.next.starts_with("stloc") || self.next.starts_with("starg");
        if (is_simple(&value.text) && (stored || !value.calls())) || (!value.place.is_empty() && !value.calls()) {
            self.push_twins(value);
            return;
        }
        // What waits below goes into temporaries first.
        self.settle(indent);
        let temp = self.temp();
        let by_ref = if value.text.starts_with("ref ") { "ref " } else { "" };
        self.out.push(format!("{}{by_ref}var {temp} = {};", "    ".repeat(indent), value.text));
        self.push_twins(self.kept(&value));
    }

    /// A fresh `tN` temporary.
    fn temp(&mut self) -> String {
        self.temps += 1;
        format!("t{}", self.temps)
    }
}

/// The index in a short-form opcode name (`ldarg.2`, `ldc.i4.7`).
fn short_index(name: &str) -> usize {
    name.rsplit('.').next().and_then(|digit| digit.parse().ok()).unwrap_or(0)
}

/// Whether an expression can be repeated without changing what it does.
fn is_simple(value: &str) -> bool {
    // `<>` stands in the names the compiler makes, such as a lambda's cache `<>c.<>9__0_0`.
    value.chars().all(|c| c.is_alphanumeric() || matches!(c, '_' | '.' | '"' | '-' | '<' | '>'))
        || value.parse::<f64>().is_ok()
}
