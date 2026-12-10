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
//! instructions that store, call for effect, branch or return into statements. A value still on
//! the stack at a branch or label (a conditional expression) is kept in a `stack_N` temporary.
//! Control flow stays as labels and `goto`; try blocks print around their handlers.

use std::collections::{BTreeSet, HashMap};
use std::io::Write;

use super::assembly::{Assembly, MethodDef};
use super::il::{Handler, Instruction, Operand};
use super::listing::{Names, declaration};
use super::xrefs::instructions;
use crate::commands::Res;
use crate::image::Image;

mod ops;

/// The lifter's state for one method.
struct Lifter<'a> {
    assembly: &'a Assembly,
    /// The token of the method being lifted.
    current: u32,
    names: Names,
    stack: Vec<String>,
    out: Vec<String>,
    temps: usize,
    /// The stack depth a label is entered with.
    depth_at: HashMap<u32, usize>,
}

/// `xref c ADDR` on an assembly: the method holding `va` as pseudo-C#.
pub fn c(image: &Image, assembly: &Assembly, va: u64, out: &mut dyn Write) -> Res {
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
    writeln!(out, " */")?;
    writeln!(out, "{}", declaration(assembly, method, &names))?;
    writeln!(out, "{{")?;
    for (slot, ty) in names.local_types.iter().enumerate() {
        writeln!(out, "    {ty} {};", names.local(slot))?;
    }
    let code = instructions(image, method);
    let mut lines = lift(assembly, method, names, &code, &body.clauses);
    // A void method's closing `return;` says nothing.
    if lines.last().is_some_and(|line| line == "    return;") {
        lines.pop();
    }
    for line in lines {
        writeln!(out, "{line}")?;
    }
    writeln!(out, "}}")?;
    Ok(())
}

/// The statements of a method's code.
fn lift(
    assembly: &Assembly,
    method: &MethodDef,
    names: Names,
    code: &[Instruction],
    clauses: &[super::il::Clause],
) -> Vec<String> {
    let mut targets = BTreeSet::new();
    for instruction in code {
        match &instruction.operand {
            Operand::Target(target) => {
                targets.insert(*target);
            }
            Operand::Targets(list) => targets.extend(list.iter().copied()),
            _ => {}
        }
    }
    let mut lifter = Lifter {
        assembly,
        current: method.token,
        names,
        stack: Vec::new(),
        out: Vec::new(),
        temps: 0,
        depth_at: HashMap::new(),
    };
    let mut indent = 1_usize;
    let mut previous_falls = true;
    for instruction in code {
        let offset = instruction.offset;
        // Close the handlers that end here and open the try blocks and handlers that start here.
        for clause in clauses.iter().filter(|clause| clause.handler_range.end == offset) {
            let _ = clause;
            indent = indent.saturating_sub(1).max(1);
            lifter.push_line(indent, "}");
        }
        for clause in clauses.iter().filter(|clause| clause.try_range.start == offset) {
            let _ = clause;
            lifter.push_line(indent, "try {");
            indent += 1;
        }
        // A filter (`catch ... when`) runs before its handler, with the exception on the stack.
        for _ in clauses.iter().filter(|clause| clause.handler == Handler::Filter(offset)) {
            indent = indent.saturating_sub(1).max(1);
            lifter.stack = vec!["ex".to_owned()];
            lifter.push_line(indent, "} filter (object ex) {");
            indent += 1;
        }
        for clause in clauses.iter().filter(|clause| clause.handler_range.start == offset) {
            indent = indent.saturating_sub(1).max(1);
            let head = match clause.handler {
                Handler::Catch(token) => {
                    lifter.stack = vec!["ex".to_owned()];
                    format!("}} catch ({} ex) {{", assembly.type_name(token))
                }
                Handler::Filter(_) => {
                    lifter.stack = vec!["ex".to_owned()];
                    "} catch (object ex) { // when the filter above returns true".to_owned()
                }
                Handler::Finally => "} finally {".to_owned(),
                Handler::Fault => "} fault {".to_owned(),
            };
            lifter.push_line(indent, &head);
            indent += 1;
        }
        if targets.contains(&offset) {
            // A value on the stack crosses into the label as `stack_N` temporaries.
            if previous_falls {
                lifter.spill(indent, offset);
            }
            let depth = lifter.depth_at.get(&offset).copied().unwrap_or(0);
            lifter.stack = (0..depth).map(|slot| format!("stack_{slot}")).collect();
            lifter.out.push(format!("IL_{offset:04x}:"));
        }
        previous_falls = lifter.step(indent, instruction);
    }
    lifter.out
}

impl Lifter<'_> {
    fn push_line(&mut self, indent: usize, text: &str) {
        self.out.push(format!("{}{text}", "    ".repeat(indent)));
    }

    fn pop(&mut self) -> String {
        self.stack.pop().unwrap_or_else(|| "stack_underflow".to_owned())
    }

    fn pop_n(&mut self, count: usize) -> Vec<String> {
        let mut values: Vec<String> = (0..count).map(|_| self.pop()).collect();
        values.reverse();
        values
    }

    /// Keep the values on the stack in `stack_N` before a jump to `target`.
    fn spill(&mut self, indent: usize, target: u32) {
        let values = std::mem::take(&mut self.stack);
        for (slot, value) in values.iter().enumerate() {
            if *value != format!("stack_{slot}") {
                self.push_line(indent, &format!("stack_{slot} = {value};"));
            }
        }
        self.depth_at.entry(target).or_insert(values.len());
        self.stack = (0..values.len()).map(|slot| format!("stack_{slot}")).collect();
    }

    /// Lift one instruction; whether control can fall through to the next.
    #[allow(clippy::too_many_lines)] // One arm per family of IL instructions.
    fn step(&mut self, indent: usize, instruction: &Instruction) -> bool {
        let name = instruction.name;
        let assembly = self.assembly;
        match (&instruction.operand, name) {
            (_, "nop" | "break" | "volatile." | "tail." | "readonly." | "unaligned." | "no." | "constrained.") => {}
            (Operand::None, _) if name.starts_with("ldarg.") => {
                let index = short_index(name);
                self.stack.push(self.names.arg(index));
            }
            (Operand::None, _) if name.starts_with("ldloc.") => {
                let index = short_index(name);
                self.stack.push(self.names.local(index));
            }
            (Operand::None, _) if name.starts_with("stloc.") => {
                let value = self.pop();
                let target = self.names.local(short_index(name));
                self.push_line(indent, &format!("{target} = {value};"));
            }
            (Operand::Var(index), "ldarg.s" | "ldarg") => self.stack.push(self.names.arg(usize::from(*index))),
            (Operand::Var(index), "ldarga.s" | "ldarga") => {
                self.stack.push(format!("ref {}", self.names.arg(usize::from(*index))));
            }
            (Operand::Var(index), "starg.s" | "starg") => {
                let value = self.pop();
                let target = self.names.arg(usize::from(*index));
                self.push_line(indent, &format!("{target} = {value};"));
            }
            (Operand::Var(index), "ldloc.s" | "ldloc") => self.stack.push(self.names.local(usize::from(*index))),
            (Operand::Var(index), "ldloca.s" | "ldloca") => {
                self.stack.push(format!("ref {}", self.names.local(usize::from(*index))));
            }
            (Operand::Var(index), "stloc.s" | "stloc") => {
                let value = self.pop();
                let target = self.names.local(usize::from(*index));
                self.push_line(indent, &format!("{target} = {value};"));
            }
            (_, "ldnull") => self.stack.push("null".to_owned()),
            (_, "arglist") => self.stack.push("__arglist".to_owned()),
            (_, "refanytype") => {
                let value = self.pop();
                self.stack.push(format!("__reftype({value})"));
            }
            (_, "cpblk" | "initblk") => {
                let [target, source, size]: [String; 3] = self.pop_n(3).try_into().unwrap_or_default();
                let call = if name == "cpblk" { "Unsafe.CopyBlock" } else { "Unsafe.InitBlock" };
                self.push_line(indent, &format!("{call}({target}, {source}, {size});"));
            }
            (Operand::None, _) if name.starts_with("ldc.i4.") => {
                let value = if name == "ldc.i4.m1" { -1 } else { i64::try_from(short_index(name)).unwrap_or(0) };
                self.stack.push(value.to_string());
            }
            (Operand::Int(value), _) if name.starts_with("ldc.") => self.stack.push(value.to_string()),
            (Operand::Float(value), _) => self.stack.push(format!("{value:?}")),
            (Operand::Token(token), "ldstr") => self.stack.push(assembly.token_text(*token)),
            (_, "dup") => {
                let value = self.pop();
                if is_simple(&value) {
                    self.stack.push(value.clone());
                    self.stack.push(value);
                } else {
                    self.temps += 1;
                    let temp = format!("t{}", self.temps);
                    self.push_line(indent, &format!("var {temp} = {value};"));
                    self.stack.push(temp.clone());
                    self.stack.push(temp);
                }
            }
            (_, "pop") => {
                // A dropped name or constant (an unused caught exception) does nothing.
                let value = self.pop();
                if !is_simple(&value) {
                    self.push_line(indent, &format!("{value};"));
                }
            }
            (_, "ret") => {
                let returns = assembly.method_sig(self.current).is_some_and(|sig| sig.ret != "void");
                if returns {
                    let value = self.pop();
                    self.push_line(indent, &format!("return {value};"));
                } else {
                    self.push_line(indent, "return;");
                }
                return false;
            }
            (_, "throw") => {
                let value = self.pop();
                self.push_line(indent, &format!("throw {value};"));
                return false;
            }
            (_, "rethrow") => {
                self.push_line(indent, "throw;");
                return false;
            }
            (_, "endfilter") => {
                let value = self.pop();
                self.push_line(indent, &format!("return {value}; // the filter's answer"));
                self.stack.clear();
                return false;
            }
            (_, "endfinally") => {
                self.stack.clear();
                return false;
            }
            (Operand::Target(target), "leave" | "leave.s") => {
                self.stack.clear();
                self.push_line(indent, &format!("goto IL_{target:04x}; // leave"));
                return false;
            }
            (Operand::Target(target), "br" | "br.s") => {
                self.spill(indent, *target);
                self.push_line(indent, &format!("goto IL_{target:04x};"));
                self.stack.clear();
                return false;
            }
            (Operand::Target(target), "brtrue" | "brtrue.s" | "brfalse" | "brfalse.s") => {
                let value = self.pop();
                let condition = self.truth(&value, name.starts_with("brtrue"));
                self.spill(indent, *target);
                self.push_line(indent, &format!("if ({}) goto IL_{target:04x};", strip_parens(&condition)));
            }
            (Operand::Target(target), _) if name.starts_with('b') => {
                let [left, right]: [String; 2] = self.pop_n(2).try_into().unwrap_or_default();
                let op = comparison(name);
                self.spill(indent, *target);
                self.push_line(indent, &format!("if ({left} {op} {right}) goto IL_{target:04x};"));
            }
            (Operand::Targets(targets), "switch") => {
                let value = self.pop();
                self.spill(indent, targets.first().copied().unwrap_or(0));
                self.push_line(indent, &format!("switch ({value}) {{"));
                for (case, target) in targets.iter().enumerate() {
                    self.depth_at.entry(*target).or_insert(0);
                    self.push_line(indent + 1, &format!("case {case}: goto IL_{target:04x};"));
                }
                self.push_line(indent, "}");
            }
            (Operand::Token(token), _) => self.token(indent, instruction, *token),
            (Operand::None, _) => self.operator(indent, name),
            _ => self.push_line(indent, &format!("/* {name} */")),
        }
        true
    }
}

/// The index in a short-form opcode name (`ldarg.2`, `ldc.i4.7`).
fn short_index(name: &str) -> usize {
    name.rsplit('.').next().and_then(|digit| digit.parse().ok()).unwrap_or(0)
}

/// Whether an expression can be repeated without changing what it does.
fn is_simple(value: &str) -> bool {
    value.chars().all(|c| c.is_alphanumeric() || matches!(c, '_' | '.' | '"' | '-')) || value.parse::<f64>().is_ok()
}

/// The C# integer types, which a branch on truth compares with 0.
const INTEGERS: [&str; 11] =
    ["int", "uint", "long", "ulong", "short", "ushort", "byte", "sbyte", "char", "nint", "nuint"];

impl Lifter<'_> {
    /// `value` as a condition that holds (`want`) or fails: an integer compares with 0, a string,
    /// object or array with `null`, anything else reads as a truth value.
    fn truth(&self, value: &str, want: bool) -> String {
        let equal = if want { "!=" } else { "==" };
        match self.type_of(value) {
            Some(ty) if INTEGERS.contains(&ty) => format!("{value} {equal} 0"),
            Some(ty) if ty == "string" || ty == "object" || ty.ends_with(']') => format!("{value} {equal} null"),
            _ if want => value.to_owned(),
            _ => negate(value),
        }
    }

    /// The declared type of an argument or local named `value`.
    pub(super) fn type_of(&self, value: &str) -> Option<&str> {
        let names = &self.names;
        let arg = names.args.iter().position(|name| name == value).and_then(|index| names.arg_types.get(index));
        let local =
            || names.locals.iter().position(|name| name == value).and_then(|index| names.local_types.get(index));
        arg.or_else(local).map(String::as_str)
    }
}

/// `!(x)`, or the opposite comparison.
fn negate(value: &str) -> String {
    for (op, opposite) in [(" == ", " != "), (" != ", " == "), (" < ", " >= "), (" > ", " <= ")] {
        if let Some(inner) = value.strip_prefix('(').and_then(|v| v.strip_suffix(')'))
            && inner.matches(op).count() == 1
            && !inner.contains('(')
        {
            return format!("({})", inner.replace(op, opposite));
        }
    }
    if is_simple(value) { format!("!{value}") } else { format!("!({})", strip_parens(value)) }
}

fn strip_parens(value: &str) -> &str {
    value.strip_prefix('(').and_then(|v| v.strip_suffix(')')).filter(|inner| !inner.contains('(')).unwrap_or(value)
}

/// The operator of a two-operand branch.
fn comparison(name: &str) -> &'static str {
    match name.trim_end_matches(".s").trim_end_matches(".un") {
        "beq" => "==",
        "bne" => "!=",
        "bge" => ">=",
        "bgt" => ">",
        "ble" => "<=",
        "blt" => "<",
        _ => "?",
    }
}
