/*
 * XRef — the commands on a .NET assembly: stats, sym, func, classes and the IL readers (#343)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Which commands answer on a .NET assembly and how. Those that read native code have nothing to
//! read in IL and say so; `data` and `dump`-style byte readers work on the image as on any other.

// Metadata rows and indexes are at most 24 bits and IL offsets 32: the casts below keep them.
#![allow(clippy::cast_possible_truncation)]

use std::fmt::Write as _;
use std::io::Write;

use super::assembly::Assembly;
use super::layout::CLI_FLAGS;
use super::listing::{Names, declaration};
use super::r2r::Machine;
use super::tables::{MEMBER_REF, PROPERTY, PROPERTY_MAP, row_of};
use crate::cli::Command;
use crate::commands::Res;
use crate::image::Image;

/// The answer to `command` on a .NET assembly; the command back for one that reads the image's
/// bytes and answers as on any other image.
pub fn run(image: &Image, assembly: &Assembly, command: Command, out: &mut dyn Write) -> Result<Res, Box<Command>> {
    // A ReadyToRun x86-64 image also holds native code: an address outside the IL goes to it.
    let native = assembly.r2r.as_ref().is_some_and(|r2r| r2r.machine == Machine::X64);
    let il = |va: u64| !native || assembly.method_at(va).is_some();
    let il_spec = |spec: &str| crate::cli::hex_address(spec).is_none_or(il);
    Ok(match command {
        Command::Stats => stats(image, assembly, out),
        Command::Sym { pattern, data: false } => super::generated::sym(assembly, &pattern, out),
        Command::Func { addrs } if addrs.iter().all(|&va| il(va)) => func(assembly, &addrs, out),
        Command::Classes { pattern, properties, methods, fields } => {
            classes(assembly, pattern.as_deref(), (properties, methods, fields), out)
        }
        Command::Refs { targets, .. } if targets.iter().all(|target| il_spec(target)) => {
            super::xrefs::refs(image, assembly, &targets, out)
        }
        Command::Istr { targets } => super::xrefs::refs(image, assembly, &targets, out),
        Command::Callers { addr, .. } if il_spec(&addr) => super::xrefs::callers(image, assembly, &addr, out),
        Command::Calls { addr, .. } if il(addr) => super::xrefs::calls(image, assembly, addr, out),
        Command::Asm { addr, from, to } if addr.or(from).is_some_and(il) => addr.or(from).map_or_else(
            || Err("asm needs an address".into()),
            |va| super::listing::asm(image, assembly, va, (from, to), out),
        ),
        Command::C { types, .. } if !types.is_empty() && !native => {
            Err("--type names the classes of native code, and a .NET listing has its types from the metadata".into())
        }
        Command::C { addrs, out: dir, .. } if addrs.iter().all(|&va| il(va)) => {
            super::lift::methods(image, assembly, &addrs, dir.as_deref(), out)
        }
        // Every method to its own file, with the obfuscation read once (a sweep of the assembly).
        Command::Dump { out: dir, src: None, fields: false, keep_gotos: false } if !native => {
            let starts: Vec<u64> = assembly.bodies.iter().map(|(range, _)| range.start).collect();
            super::lift::methods(image, assembly, &starts, Some(&dir), out)
        }
        command @ Command::Members { .. } => return Err(Box::new(command)),
        command if native => return Err(Box::new(command)),
        Command::Resources { pattern } => resources(image, assembly, pattern.as_deref(), out),
        command @ (Command::Data { .. } | Command::Deps(_)) => return Err(Box::new(command)),
        _ => Err(NATIVE_ONLY.into()),
    })
}

/// What a native-code command says on an assembly.
const NATIVE_ONLY: &str = "this command reads native code, and a .NET assembly holds IL: \
     stats, sym, func, classes, refs, callers, calls, asm, c, dump --out DIR and data answer on it";

fn stats(image: &Image, assembly: &Assembly, out: &mut dyn Write) -> Res {
    let il: usize = assembly.methods.iter().filter_map(|m| m.body.as_ref()).map(|(_, b)| b.code.len()).sum();
    writeln!(out, "functions {}  IL {il} bytes", assembly.bodies.len())?;
    let kind = if assembly.layout.pe32_plus { "PE32+" } else { "PE32" };
    let flags: Vec<&str> =
        CLI_FLAGS.iter().filter(|(bit, _)| assembly.cli.flags & bit != 0).map(|(_, name)| *name).collect();
    writeln!(
        out,
        "format .NET assembly ({kind}, machine {:#06x}), metadata {}, CLI header {}.{}, flags {:#x} ({})",
        assembly.layout.machine,
        assembly.md.version,
        assembly.cli.runtime.0,
        assembly.cli.runtime.1,
        assembly.cli.flags,
        flags.join(" ")
    )?;
    let [major, minor, build, revision] = assembly.version;
    let mvid =
        assembly.md.heaps.guid(assembly.md.tables.get(super::tables::MODULE, 1, 2)).map(guid_text).unwrap_or_default();
    writeln!(out, "assembly {} {major}.{minor}.{build}.{revision}, module version id {mvid}", assembly.name)?;
    let t = &assembly.md.tables;
    writeln!(
        out,
        "types {}  methods {}  fields {}  member references {}  user strings {}",
        assembly.types.len(),
        assembly.methods.len(),
        assembly.fields.len(),
        t.rows[MEMBER_REF],
        assembly.md.heaps.user_string_entries().len()
    )?;
    let references = assembly.references();
    if !references.is_empty() {
        writeln!(out, "references {}", references.join(", "))?;
    }
    if let Some((va, _)) = assembly.method(assembly.cli.entry_point).and_then(|m| m.body.as_ref()) {
        writeln!(out, "entry point {va:#x} {}", assembly.method_name(assembly.cli.entry_point))?;
    }
    match &assembly.r2r {
        Some(r2r) => writeln!(
            out,
            "ReadyToRun {}.{}: {} code for {} methods and {} generic instantiations in {} runtime functions{}",
            r2r.version.0,
            r2r.version.1,
            r2r.machine.name(),
            r2r.entry_points.len(),
            r2r.instances.len(),
            r2r.functions.len(),
            if r2r.machine == Machine::X64 {
                "; the native commands read it at its addresses, `sym` gives each method's"
            } else {
                "; `sym` gives each method's native address"
            }
        )?,
        None if assembly.cli.managed_native.0 != 0 => writeln!(out, "ReadyToRun: a native header xref does not read")?,
        None => writeln!(out, "ReadyToRun no")?,
    }
    match &assembly.pdb {
        Some(pdb) => {
            let lines = (1..=assembly.methods.len() as u32).filter(|&row| !pdb.sequence_points(row).is_empty()).count();
            writeln!(out, "portable PDB: {} documents, {lines} methods with lines", pdb.documents.len())?;
        }
        None => writeln!(out, "portable PDB: none next to the assembly")?,
    }
    if assembly.r2r.as_ref().is_none_or(|r2r| r2r.machine != Machine::X64) {
        writeln!(out, "code is IL: asm, c, calls, callers and refs read it; the native analyses do not apply")?;
    } else {
        writeln!(out, "native functions {}", image.functions.len())?;
    }
    let analysis = super::deobf::Analysis::new(image, assembly);
    super::deobf::report::stats(&analysis, out)?;
    stub_stats(assembly, out)?;
    embedded_stats(super::deobf::embedded::recover(&analysis, None).as_ref(), out)
}

/// The stub bodies of methods restored at run time, those the module initializer wrote back and
/// those still stubs (#413).
fn stub_stats(assembly: &Assembly, out: &mut dyn Write) -> Res {
    // A protected assembly has tens of thousands: the first few say why, `c` marks each.
    const SHOWN: usize = 10;
    let Some(stubs) = assembly.body_stubs.as_deref() else { return Ok(()) };
    writeln!(out, "stub bodies: {} of {} methods", stubs.before, stubs.methods)?;
    if let Some((initializer, restored)) = &stubs.restorer {
        let left = stubs.left.len();
        if *restored > 0 || stubs.hooked == 0 {
            writeln!(out, "stub bodies restored: {restored} written into the image by {initializer}, {left} left")?;
        }
        if stubs.hooked > 0 {
            writeln!(
                out,
                "stub bodies restored: {} through the JIT hook table {initializer} built, {left} left",
                stubs.hooked
            )?;
        }
    }
    for (&row, (shape, reason)) in stubs.left.iter().take(SHOWN) {
        let token = (super::tables::METHOD_DEF as u32) << 24 | row;
        writeln!(out, "stub body {} ({shape}): {reason}", assembly.method_name(token))?;
    }
    if stubs.left.len() > SHOWN {
        writeln!(out, "stub bodies: {} more, each marked in `c`", stubs.left.len() - SHOWN)?;
    }
    Ok(())
}

/// The assemblies an `AssemblyResolve` handler loads from resources, and those it could not (#412).
fn embedded_stats(embedded: Option<&super::deobf::embedded::Embedded>, out: &mut dyn Write) -> Res {
    let Some(embedded) = embedded else { return Ok(()) };
    let (found, failed): (Vec<_>, Vec<_>) = embedded.members.iter().partition(|member| member.bytes.is_ok());
    let list: Vec<String> = found
        .iter()
        .map(|member| {
            let size = member.bytes.as_ref().map_or(0, Vec::len);
            format!("{} ({}, {size} bytes)", member.name, member.resource.as_deref().unwrap_or("?"))
        })
        .collect();
    writeln!(
        out,
        "embedded assemblies {} recovered through the AssemblyResolve handler {}{}{}",
        found.len(),
        embedded.handler,
        if list.is_empty() { "" } else { ": " },
        list.join(", ")
    )?;
    for member in failed {
        if let Err(reason) = &member.bytes {
            writeln!(out, "embedded assembly {} not recovered: {reason}", member.name)?;
        }
    }
    if !found.is_empty() {
        writeln!(out, "`members` lists them; `-b FILE!NAME` opens one")?;
    }
    Ok(())
}

/// A GUID as text, its first three fields little-endian.
fn guid_text(guid: [u8; 16]) -> String {
    let hex = |bytes: &[u8]| {
        bytes.iter().fold(String::new(), |mut text, byte| {
            let _ = write!(text, "{byte:02x}");
            text
        })
    };
    let reversed = |bytes: &[u8]| hex(&bytes.iter().rev().copied().collect::<Vec<_>>());
    format!(
        "{}-{}-{}-{}-{}",
        reversed(&guid[..4]),
        reversed(&guid[4..6]),
        reversed(&guid[6..8]),
        hex(&guid[8..10]),
        hex(&guid[10..])
    )
}

fn func(assembly: &Assembly, addrs: &[u64], out: &mut dyn Write) -> Res {
    for &va in addrs {
        let Some(method) = assembly.method_at(va) else {
            match assembly.native_name_at(va) {
                Some(name) => writeln!(out, "{va:#x}  ReadyToRun code of {name}")?,
                None => writeln!(out, "{va:#x}  no method body")?,
            }
            continue;
        };
        let Some((start, body)) = &method.body else { continue };
        let end = start + (body.header_size + body.code.len()) as u64;
        let code = start + body.header_size as u64;
        let mut line = format!(
            "{va:#x}  {start:#x}..{end:#x}  {}  token {:#010x}{}",
            assembly.method_name(method.token),
            method.token,
            super::generated::mark(assembly, method.token)
        );
        if let Some(offset) = va.checked_sub(code) {
            let _ = write!(line, "  IL_{offset:04x}");
            if let Some((file, number)) =
                assembly.pdb.as_ref().and_then(|pdb| pdb.line_at(row_of(method.token), offset as u32))
            {
                let _ = write!(line, "  {file}:{number}");
            }
        }
        writeln!(out, "{line}")?;
    }
    Ok(())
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

fn classes(
    assembly: &Assembly,
    pattern: Option<&str>,
    (properties, methods, fields): (bool, bool, bool),
    out: &mut dyn Write,
) -> Res {
    let mut count = 0;
    for ty in &assembly.types {
        let name = assembly.def_name(ty);
        if pattern.is_some_and(|pattern| !name.contains(pattern)) || name == "<Module>" {
            continue;
        }
        let kind = type_kind(assembly, ty.flags, ty.extends);
        let base = if ty.extends == 0 { String::new() } else { format!(" : {}", assembly.type_name(ty.extends)) };
        writeln!(
            out,
            "{name}  {kind}{base}  token {:#010x}, {} fields, {} methods",
            ty.token,
            ty.fields.len(),
            ty.methods.len()
        )?;
        if fields {
            for field in ty.fields.clone().filter_map(|row| assembly.fields.get(row as usize - 1)) {
                let modifier = if field.flags & 0x10 != 0 { "static " } else { "" };
                writeln!(
                    out,
                    "  field {:#010x}  {modifier}{} {}{}",
                    field.token,
                    assembly.field_type(field),
                    field.name,
                    super::generated::mark(assembly, field.token)
                )?;
            }
        }
        if methods {
            for method in ty.methods.clone().filter_map(|row| assembly.methods.get(row as usize - 1)) {
                let names = Names::of(assembly, method);
                let at = method.body.as_ref().map_or_else(|| "-".repeat(10), |(va, _)| format!("{va:#x}"));
                let mark = super::generated::mark(assembly, method.token);
                writeln!(out, "  method {at}  {}{mark}", declaration(assembly, method, &names))?;
            }
        }
        if properties {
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

/// `xref resources` on an assembly: its managed resources (`ManifestResource` rows) held in the
/// file, each a 32-bit length and its bytes at an offset into the CLI header's resources.
fn resources(image: &Image, assembly: &Assembly, pattern: Option<&str>, out: &mut dyn Write) -> Res {
    let t = &assembly.md.tables;
    let (base_rva, _) = assembly.cli.resources;
    let mut count = 0;
    for row in 1..=t.rows[super::tables::MANIFEST_RESOURCE] {
        let name = assembly.md.heaps.string(t.get(super::tables::MANIFEST_RESOURCE, row, 2));
        // A resource of another file or assembly has a non-zero implementation.
        let external = t.get(super::tables::MANIFEST_RESOURCE, row, 3) != 0;
        if pattern.is_some_and(|pattern| !name.contains(pattern)) || external || base_rva == 0 {
            continue;
        }
        let rva = base_rva.wrapping_add(t.get(super::tables::MANIFEST_RESOURCE, row, 0));
        let Some(header) = assembly.layout.bytes(&image.data, (rva, 4)) else { continue };
        let size = u32::from_le_bytes(header.try_into().unwrap_or_default());
        let head = assembly.layout.bytes(&image.data, (rva + 4, size.min(8))).unwrap_or_default();
        let kind = match head {
            [0xce, 0xca, 0xef, 0xbe, ..] => ".resources",
            [0x89, b'P', b'N', b'G', ..] => "PNG image",
            [b'<', ..] => "XML or text",
            [b'P', b'K', 3, 4, ..] => "zip",
            [0x1f, 0x8b, ..] => "gzip",
            _ => "data",
        };
        writeln!(out, "{:#x}  {name}  {size} bytes  {kind}", assembly.layout.base + u64::from(rva) + 4)?;
        count += 1;
    }
    writeln!(out, "{count} resources")?;
    Ok(())
}
