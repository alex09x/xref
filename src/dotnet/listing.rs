/*
 * XRef — `xref asm` on a .NET method: the IL with resolved tokens, names and lines (#343)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! The listing of a method: its declaration, maximum stack and locals, then each instruction at
//! its address and IL offset with what its operand names (a method, field, type or string by
//! token, an argument or local by name, a branch target by offset), the source line where a
//! portable PDB gives one, and the exception clauses.

use std::io::Write;

use super::assembly::{Assembly, MethodDef};
use super::il::{Handler, Instruction, Operand};
use super::xrefs::{code_va, instructions, target_text};
use crate::commands::Res;
use crate::image::Image;

/// The names of a method's parameters (`this` first for an instance method) and locals.
pub struct Names {
    pub args: Vec<String>,
    pub locals: Vec<String>,
    pub arg_types: Vec<String>,
    pub local_types: Vec<String>,
}

impl Names {
    pub fn of(assembly: &Assembly, method: &MethodDef) -> Self {
        let sig = assembly.method_sig(method.token).unwrap_or_default();
        let mut args = Vec::new();
        let mut arg_types = Vec::new();
        if sig.has_this {
            args.push("this".to_owned());
            arg_types.push(assembly.type_def(method.owner).map(|ty| assembly.def_name(ty)).unwrap_or_default());
        }
        let named = assembly.param_names(method);
        for (index, ty) in sig.params.iter().enumerate() {
            let name = named.get(index).filter(|name| readable(name));
            // A parameter named like a keyword is marked, or it would read as one (#502).
            let name = name
                .map(|name| if matches!(name.as_str(), "base" | "this") { format!("@{name}") } else { name.clone() });
            args.push(name.unwrap_or_else(|| format!("arg_{index}")));
            arg_types.push(ty.clone());
        }
        let local_types = assembly.locals(method);
        let pdb = assembly.pdb.as_ref().map(|pdb| pdb.locals(super::tables::row_of(method.token))).unwrap_or_default();
        let locals = (0..local_types.len())
            .map(|slot| {
                pdb.iter()
                    .find(|(known, _)| usize::from(*known) == slot)
                    .map_or_else(|| format!("V_{slot}"), |(_, name)| name.clone())
            })
            .collect();
        Self { args, locals, arg_types, local_types }
    }

    /// The argument an `ldarg`-family instruction names: by its short form or its operand.
    pub fn arg(&self, index: usize) -> String {
        self.args.get(index).cloned().unwrap_or_else(|| format!("arg_{index}"))
    }

    pub fn local(&self, index: usize) -> String {
        self.locals.get(index).cloned().unwrap_or_else(|| format!("V_{index}"))
    }
}

/// Whether a parameter name prints as something: an obfuscator leaves parameters nameless, or
/// names them with spaces or invisible characters.
fn readable(name: &str) -> bool {
    !name.is_empty() && name.chars().all(|c| !c.is_whitespace() && !c.is_control() && !invisible(c))
}

/// A character that takes no room when printed: zero-width spaces and joiners, the byte-order
/// mark, bidirectional controls.
const fn invisible(c: char) -> bool {
    matches!(c, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{2064}' | '\u{FEFF}')
}

/// What an instruction's operand names, as text.
pub fn operand_text(assembly: &Assembly, names: &Names, instruction: &Instruction) -> String {
    let short = |name: &str| name.rsplit('.').next().and_then(|digit| digit.parse::<usize>().ok());
    match &instruction.operand {
        Operand::None if instruction.name.starts_with("ldarg.") || instruction.name.starts_with("starg.") => {
            short(instruction.name).map(|index| format!("  // {}", names.arg(index))).unwrap_or_default()
        }
        Operand::None if instruction.name.starts_with("ldloc.") || instruction.name.starts_with("stloc.") => {
            short(instruction.name).map(|index| format!("  // {}", names.local(index))).unwrap_or_default()
        }
        Operand::None => String::new(),
        Operand::Int(value) => format!(" {value}"),
        Operand::Float(value) => format!(" {value:?}"),
        Operand::Var(index) if instruction.name.contains("arg") => format!(" {}", names.arg(usize::from(*index))),
        Operand::Var(index) if instruction.name.contains("loc") => format!(" {}", names.local(usize::from(*index))),
        Operand::Var(value) => format!(" {value}"),
        Operand::Target(target) => format!(" IL_{target:04x}"),
        Operand::Targets(targets) => {
            format!(" ({})", targets.iter().map(|target| format!("IL_{target:04x}")).collect::<Vec<_>>().join(", "))
        }
        Operand::Token(token) if super::xrefs::is_call(instruction) && instruction.code != 0x29 => {
            format!(" {}", target_text(assembly, *token))
        }
        Operand::Token(token) => format!(" {}", assembly.token_text(*token)),
    }
}

/// A method's declaration: `static string Describe(int which, double size)`.
pub fn declaration(assembly: &Assembly, method: &MethodDef, names: &Names) -> String {
    let sig = assembly.method_sig(method.token).unwrap_or_default();
    let offset = usize::from(sig.has_this);
    let params: Vec<String> =
        sig.params.iter().enumerate().map(|(index, ty)| format!("{ty} {}", names.arg(index + offset))).collect();
    let generic = if method.generic_params.is_empty() {
        String::new()
    } else {
        format!("<{}>", method.generic_params.join(", "))
    };
    // A method the runtime or native code implements: `InternalCall` or P/Invoke.
    let external = if method.impl_flags & 0x1000 != 0 || method.flags & 0x2000 != 0 { "extern " } else { "" };
    let modifier = if method.flags & 0x0010 != 0 {
        "static "
    } else if method.flags & 0x0400 != 0 {
        "abstract "
    } else if method.flags & 0x0040 != 0 {
        "virtual "
    } else {
        ""
    };
    format!("{external}{modifier}{} {}{generic}({})", sig.ret, method.name, params.join(", "))
}

/// `xref asm ADDR`: the IL of the method holding `va`, from `from` to `to` when given.
pub fn asm(image: &Image, assembly: &Assembly, va: u64, range: (Option<u64>, Option<u64>), out: &mut dyn Write) -> Res {
    let methods = assembly.methods_named(va);
    let method = *methods.first().ok_or_else(|| format!("{va:#x}: no method body holds this address"))?;
    let Some((start, body)) = &method.body else { return Ok(()) };
    let end = start + (body.header_size + body.code.len()) as u64;
    let _scope = assembly.scope(method);
    let names = Names::of(assembly, method);
    writeln!(out, "{}  {start:#x}..{end:#x}  token {:#010x}", assembly.method_name(method.token), method.token)?;
    writeln!(out, "  {}", declaration(assembly, method, &names))?;
    // The other methods that share this body (#465).
    for other in methods.iter().skip(1) {
        let _scope = assembly.scope(other);
        let decl = declaration(assembly, other, &Names::of(assembly, other));
        writeln!(out, "  same body: {}  token {:#010x}  {decl}", assembly.method_name(other.token), other.token)?;
    }
    let locals: Vec<String> =
        names.local_types.iter().enumerate().map(|(slot, ty)| format!("{ty} {}", names.local(slot))).collect();
    let init = if body.init_locals { "init " } else { "" };
    writeln!(out, "  .maxstack {}  .locals {init}({})", body.max_stack, locals.join(", "))?;
    let code = code_va(method).unwrap_or(*start);
    let row = super::tables::row_of(method.token);
    let points = assembly.pdb.as_ref().map(|pdb| pdb.sequence_points(row)).unwrap_or_default();
    for instruction in instructions(image, method) {
        let at = code + u64::from(instruction.offset);
        if range.0.is_some_and(|from| at < from) || range.1.is_some_and(|to| at >= to) {
            continue;
        }
        if let (Some(pdb), Some(point)) =
            (&assembly.pdb, points.iter().find(|point| point.il_offset == instruction.offset && !point.hidden))
        {
            let file = pdb.documents.get(point.document).map_or("?", String::as_str);
            writeln!(out, "  // {file}:{}", point.line)?;
        }
        let operand = operand_text(assembly, &names, &instruction);
        writeln!(out, "{at:#x}  IL_{:04x}  {}{operand}", instruction.offset, instruction.name)?;
    }
    for clause in &body.clauses {
        let handler = match clause.handler {
            Handler::Catch(token) => format!("catch {}", assembly.type_name(token)),
            Handler::Filter(offset) => format!("filter IL_{offset:04x}"),
            Handler::Finally => "finally".to_owned(),
            Handler::Fault => "fault".to_owned(),
        };
        writeln!(
            out,
            "  .try IL_{:04x}..IL_{:04x}  {handler}  IL_{:04x}..IL_{:04x}",
            clause.try_range.start, clause.try_range.end, clause.handler_range.start, clause.handler_range.end
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod readable_tests {
    use super::readable;

    #[test]
    fn blank_and_invisible_parameter_names_are_not_names() {
        assert!(readable("count") && readable("_x1"));
        for name in ["", " ", "\u{2000}", "\u{200B}", "a\u{FEFF}", "\t"] {
            assert!(!readable(name), "{name:?}");
        }
    }
}
