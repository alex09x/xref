/*
 * xref — Ultra blazing fast cross-references of an x86-64 ELF binary
 * Copyright (c) 2026 Alexander Panasenko
 *
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Command dispatch and the reference commands: stats, func, refs, imm, callers and error.

use std::collections::HashMap;
use std::error::Error;
use std::io::Write;
use std::ops::{Range, RangeInclusive};

use crate::cli::{Command, hex_address};
use crate::image::Image;
use crate::reach::{reach, windows};
use crate::scan::{self, Hit, Query};
use crate::tables::{Table, arm_indices, tables};
use crate::{listing, source};

pub type Res = Result<(), Box<dyn Error>>;

pub fn function(image: &Image, addr: u64) -> Result<Range<u64>, Box<dyn Error>> {
    image.function_at(addr).ok_or_else(|| format!("no function contains {addr:#x}").into())
}

pub fn print_hits(image: &Image, out: &mut dyn Write, hits: &[Hit]) -> Res {
    for hit in hits {
        writeln!(
            out,
            "{:#x}  in {:#x}{}  {}",
            hit.ip,
            hit.function.start,
            crate::names::suffix(image, hit.function.start),
            hit.text
        )?;
    }
    writeln!(out, "{} hits", hits.len())?;
    Ok(())
}

#[allow(clippy::too_many_lines)]
pub fn run(image: &Image, command: Command, out: &mut dyn Write) -> Res {
    if image.metadata.arm64 && !crate::arm64::supports(&command) {
        return Err(crate::arm64::unsupported().into());
    }
    if image.metadata.i386 && !crate::i386::supports(&command) {
        return Err(crate::i386::unsupported().into());
    }
    // A .NET assembly answers from its metadata and IL (#343).
    let command = match crate::dotnet::assembly(image) {
        Some(assembly) => match crate::dotnet::cli::run(image, assembly, command, out) {
            Ok(result) => return result,
            Err(command) => *command,
        },
        None => command,
    };
    match command {
        Command::Query { .. }
        | Command::Mcp { .. }
        | Command::Symbolize(_)
        | Command::Profile { .. }
        | Command::Edges { .. } => Err("structured and live modes require the process-level dispatcher".into()),
        Command::Stats => stats(image, out),
        Command::Deps(args) => crate::provenance::cli::run(image, &args, out),
        Command::Sym { pattern, data: true } => crate::globals_c::sym(image, &pattern, out),
        Command::Sym { pattern, data: false } => {
            let matched: Vec<_> = image.symbols.iter().filter(|(_, name)| name.contains(&pattern)).collect();
            for (addr, name) in &matched {
                writeln!(out, "{addr:#x}  {name}")?;
            }
            writeln!(out, "{} symbols", matched.len())?;
            // Imports by their GOT slot: `args` and `callers` take the name or the slot.
            let imports: Vec<_> = image.imports.iter().filter(|(_, name)| name.contains(&pattern)).collect();
            if !imports.is_empty() {
                for (slot, name) in &imports {
                    writeln!(out, "{slot:#x}  {name} (import, GOT slot)")?;
                }
                writeln!(out, "{} imports", imports.len())?;
            }
            Ok(())
        }
        Command::Func { addrs } => func(image, &addrs, out),
        Command::Resources { pattern } => crate::pascal::resources::run(image, pattern.as_deref(), out),
        Command::Members { out: dir, .. } => crate::members::run(image, dir.as_deref(), out),
        Command::Classes { pattern, methods, fields, exact, .. } if crate::il2cpp::il2cpp(image).is_some() => {
            let il2cpp = crate::il2cpp::il2cpp(image).ok_or("no IL2CPP metadata")?;
            crate::il2cpp::cli::classes(il2cpp, pattern.as_deref(), exact, (methods, fields), out)
        }
        Command::Classes { pattern, properties, methods, fields, exact } => {
            let show = crate::pascal::cli::Show { properties, methods, fields };
            crate::pascal::cli::run(image, pattern.as_deref(), exact, show, out)
        }
        Command::Refs { targets, back: _, inline: true } | Command::Istr { targets } => {
            crate::inline::refs_inline(image, &targets, out)
        }
        Command::Refs { targets, back, inline: false } => refs(image, &targets, back, out),
        Command::Imm { value, store, cmp, within } => scoped(image, within, &Query::Imm { value, store, cmp }, out),
        Command::Const { bytes: Some(bytes), limit, .. } => {
            crate::const_bytes::run(image, &crate::const_bytes::parse_hex(&bytes)?, limit, out)
        }
        Command::Const { f64, f32, u64, u32, bytes: None, limit } => {
            use crate::const_value::Constant;
            let constant = match (f64, f32, u64, u32) {
                (Some(value), ..) => Constant::f64(value),
                (_, Some(value), ..) => Constant::f32(value),
                (_, _, Some(value), _) => Constant::u64(value),
                (.., Some(value)) => {
                    Constant::u32(u32::try_from(value).map_err(|_| "--u32 value is wider than 32 bits")?)
                }
                _ => return Err("const needs --f64, --f32, --u64 or --u32".into()),
            };
            crate::const_value::run(image, &constant, limit, out)
        }
        Command::Disp { who_serializes: true, .. } if image.metadata.arm64 => {
            Err("disp --who-serializes reads x86-64 code only; on an arm64 image use disp without it".into())
        }
        Command::Disp { stack, stride, .. } if image.metadata.arm64 && (stack || stride.is_some()) => {
            Err("disp --stack and --stride read x86-64 code only; on an arm64 image use --write, --lea, --all or --in"
                .into())
        }
        Command::Disp { values, within, who_serializes: true, .. } => {
            let one;
            let functions: &[Range<u64>] = match within {
                Some(addr) => {
                    one = [function(image, addr)?];
                    &one
                }
                None => &image.functions,
            };
            crate::disp::serialized::run(image, functions, &values, out)
        }
        Command::Disp { values, write, lea, all, stride, stack, within, who_serializes: false } => {
            disp(image, &values, crate::disp::DispOptions { write, lea, stride, stack }, all, within, out)
        }
        Command::Callers { addr, with_observed } => {
            // An import (`memcpy`, its GOT slot or PLT stub): the calls through either.
            if with_observed.is_none()
                && let Some(import) = crate::graph::import_named(image, &addr)
            {
                return import_callers(image, &import, out);
            }
            let addr = crate::graph::resolve_addr(image, &addr)?;
            match with_observed {
                Some(path) => crate::trace_frontend::observed_graph::callers(image, &format!("{addr:#x}"), &path, out),
                None => callers(image, addr, out),
            }
        }
        Command::Calls { addr, order } => {
            if order {
                crate::call_order::order(image, addr, out)
            } else {
                listing::calls(image, addr, out)
            }
        }
        Command::Table { addr, stride, count } => crate::vtables::table(image, addr, stride, count, out),
        // AArch64 code: the AAPCS64 lifter (#347).
        Command::Args { addr, .. } if image.metadata.arm64 => crate::arm64::lift::args(image, &addr, out),
        Command::C { addrs, types, .. } if image.metadata.arm64 => {
            crate::pascal::stated::resolve(image, &types)?;
            addrs.iter().try_for_each(|&va| crate::arm64::lift::c(image, va, out))
        }
        Command::Args { addr, max, filter } => crate::args::args(image, &addr, max, filter.as_deref(), out),
        Command::Callargs { value, callee, limit, .. } if image.metadata.arm64 => {
            let options = crate::callargs::CallArgsOptions { value, slot: None, callee, limit };
            crate::arm64::lift::callargs(image, &options, out)
        }
        Command::Callargs { value, arg, callee, limit } => {
            crate::callargs::callargs(image, &crate::callargs::CallArgsOptions { value, slot: arg, callee, limit }, out)
        }
        Command::Card { addr, json } => crate::card::card(image, &addr, json, out),
        Command::Find { calls, refs, imm, store, cmp, disp, write, lea, src, size, any, back, insn, class } => {
            let (imm_mode, disp_mode) = ((store, cmp), (write, lea));
            let spec = crate::find::FindSpec { calls, refs, imm, imm_mode, disp, disp_mode, src, size, any, back };
            if insn.is_empty() && class.is_empty() {
                crate::find::find(image, &spec, out)
            } else {
                crate::find::find_with_instructions(image, &spec, &insn, &class, out)
            }
        }
        Command::Path { from, to, to_any, depth, with_observed, via_vtables } => match (to, with_observed) {
            (Some(to), Some(path)) => crate::trace_frontend::observed_graph::path(image, &from, &to, depth, &path, out),
            (Some(to), None) => crate::graph::path_with(image, &from, &to, depth, via_vtables, out),
            (None, _) => crate::graph::reach::reach_any(image, &from, &to_any, depth, out),
        },
        Command::Tree { addr, callers, callees, depth, with_observed } => match with_observed {
            Some(path) => crate::trace_frontend::observed_graph::tree(
                image,
                &addr,
                callers,
                callees || !callers,
                depth,
                &path,
                out,
            ),
            None => crate::graph::tree(image, &addr, callers, depth, out),
        },
        Command::Match(args) => crate::matching_cli::run(image, &args, out),
        Command::Twins { addr, top, min_score, json } => {
            crate::twins::run(image, &addr, &crate::twins::TwinsOptions { top, min_score, json }, out)
        }
        Command::Route { name, top, depth, json } => {
            crate::route::run(image, &name, &crate::route::Options { top, depth, json }, out)
        }
        Command::Asm { addr, from, to } => {
            listing::asm(image, addr.or(from).ok_or("asm needs <ADDR> or --from")?, from, to, out)
        }
        Command::C { addrs, from, to, out: out_dir, fields, keep_gotos, only_paths_to, types } => {
            crate::pascal::stated::resolve(image, &types)?;
            crate::dump::decomp_with_mode(
                image,
                &addrs,
                &crate::c::COptions { from, to, keep_gotos, only_paths_to, types, ..Default::default() },
                fields,
                out_dir.as_deref(),
                out,
            )
        }
        Command::Slice { addr, to: Some(to), .. } if image.metadata.arm64 => {
            crate::arm64::lift::slice(image, &addr, &to, out)
        }
        Command::Slice { addr, to, to_field, fields, keep_gotos } => {
            let target = to_field.as_deref().or(to.as_deref()).ok_or("either --to or --to-field is required")?;
            if keep_gotos {
                crate::slice::slice_fn_with_mode(image, &addr, target, fields, true, out)
            } else {
                crate::slice::slice_fn(image, &addr, target, fields, out)
            }
        }
        Command::DiffC { other, addrs, target, fields } => match (other, addrs.as_slice(), target.as_deref()) {
            (Some(other), _, target) if image.metadata.arm64 => {
                let other_image = crate::arm64::same_architecture(Image::load(&other)?, &other)?;
                // Counterparts are matched on x86-64 code: on arm64 the counterpart is named.
                let target = target.ok_or("on an arm64 image diff-c --other needs --target ADDR")?;
                crate::diffc::diff_c(image, &other_image, &addrs, Some(target), fields, out)
            }
            (Some(other), _, target) => {
                let other_image = crate::arm64::x86_64(Image::load(&other)?, &other)?;
                crate::diffc::diff_c(image, &other_image, &addrs, target, fields, out)
            }
            (None, [a, b], None) => crate::diffc::diff_c_within(image, a, b, fields, out),
            (None, [a], Some(b)) => crate::diffc::diff_c_within(image, a, b, fields, out),
            (None, ..) => Err("diff-c without --other compares two functions of this binary: diff-c A B".into()),
        },
        Command::Dump { out: out_dir, src, fields, keep_gotos } => {
            if keep_gotos {
                crate::dump::dump_tree_with_mode(image, &out_dir, src.as_deref(), fields, true, out)
            } else {
                crate::dump::dump_tree(image, &out_dir, src.as_deref(), fields, out)
            }
        }
        Command::Error { text, back } => error(image, &text, back, out),
        Command::Changes(args) => crate::changes::run(&args, out),
        Command::Stat(command) => crate::profile::stat::run_offline(&command, out),
        Command::Errors { target, table, back, diff, json } => {
            crate::errors_table::run(image, &crate::errors_table::Options { target, table, back, diff, json }, out)
        }
        Command::Origin { target, back, depth, limit, slice, arg_depth } => crate::origin::origin(
            image,
            &target,
            &crate::origin::OriginOptions { back, depth, limit, slice, arg_depth },
            out,
        ),
        Command::Variant { addr, indices, table, names_from } => {
            let indices = crate::variant::parse_indices(&indices)?;
            crate::variant::variants_named(image, addr, &indices, table, names_from, out)
        }
        Command::Arm { addrs } => crate::variant::arms(image, &addrs, out),
        Command::Run { addr, args, mem, stubs, cases, max_steps, json } => crate::emu::run(
            image,
            &crate::emu::RunOptions {
                addr: &addr,
                args: &args,
                mem: &mem,
                stubs: &stubs,
                cases: cases.as_deref(),
                max_steps,
                json,
            },
            out,
        ),
        Command::Src { addr } => source::src(image, addr, out),
        Command::Where { pattern, line } => source::places(image, &pattern, line, out),
        Command::Files { pattern } => source::files(image, pattern.as_deref(), out),
        Command::Layout { addr, reg, callees } => crate::layout::layout(image, &addr, &reg, callees, out),
        field @ Command::Field { .. } => run_field(image, field, out),
        Command::Schema { root, diff, json } => {
            let options = crate::schema::Options { root: root.as_deref(), diff: diff.as_deref(), json };
            crate::schema::schema(image, &options, out)
        }
        #[cfg(unix)]
        Command::FieldDaemon => Err("field-daemon is started by `xref field`; it is not a query".into()),
        #[cfg(not(windows))]
        Command::Live(_) => Err("structured and live modes require the process-level dispatcher".into()),
        Command::Data { va, as_type, count, max_len } => crate::data::run(image, va, as_type, count, max_len, out),
    }
}

/// Keys `field --within FN` queries at most (the key-set search takes 2..=16 keys).
const MAX_INFERRED_KEYS: usize = 16;

fn run_field(image: &Image, command: Command, out: &mut dyn Write) -> Res {
    let Command::Field {
        name,
        keys,
        within,
        json,
        min_offsets,
        min_keys,
        exhaustive_key_seeds,
        max_functions,
        max_instructions,
        write,
        writes_all_of,
        writer_root,
        limit,
        layout_only,
    } = command
    else {
        return Err("field command expected".into());
    };
    let options = crate::serde_fields::FieldOptions {
        min_offsets,
        write_only: write,
        writes_all_of: writes_all_of
            .map_or_else(Vec::new, |names| names.split(',').map(str::trim).map(str::to_owned).collect()),
        writer_root,
        limit,
        layout_only,
        min_keys,
        exhaustive_key_seeds,
        max_functions,
        max_instructions,
    };
    match (name, keys) {
        (Some(name), None) => crate::serde_fields::field(image, &name, within.as_deref(), json, &options, out),
        (None, Some(keys)) => {
            let keys = keys.split(',').map(str::trim).map(str::to_owned).collect::<Vec<_>>();
            crate::serde_fields::field_by_keys(image, &keys, within.as_deref(), json, &options, out)
        }
        (None, None) => {
            // `field --within FN`: the keys FN passes as (ptr, len) literals, and the layout they read.
            let spec = within.as_deref().ok_or("provide NAME, --keys, or --within")?;
            let f = crate::graph::resolve(image, spec)?;
            let mut keys = crate::literal_len::passed_keys(image, &f);
            if keys.is_empty() {
                return Err(format!("no key literals passed as (ptr, len) in {:#x}..{:#x}", f.start, f.end).into());
            }
            if keys.len() > MAX_INFERRED_KEYS {
                eprintln!(
                    "xref: {} key literals in {:#x}; querying the first {MAX_INFERRED_KEYS} (name others with --keys)",
                    keys.len(),
                    f.start
                );
                keys.truncate(MAX_INFERRED_KEYS);
            }
            let options = crate::serde_fields::FieldOptions { layout_only: true, ..options };
            if let [key] = keys.as_slice() {
                return crate::serde_fields::field(image, key, within.as_deref(), json, &options, out);
            }
            let options = crate::serde_fields::FieldOptions { min_keys: options.min_keys.or(Some(1)), ..options };
            crate::serde_fields::field_by_keys(image, &keys, within.as_deref(), json, &options, out)
        }
        _ => Err("provide either positional NAME or --keys, but not both".into()),
    }
}

/// Hits of `query` in every function, or only in the one containing `within`.
fn scoped(image: &Image, within: Option<u64>, query: &Query, out: &mut dyn Write) -> Res {
    let one;
    let functions: &[Range<u64>] = match within {
        Some(addr) => {
            one = [function(image, addr)?];
            &one
        }
        None => &image.functions,
    };
    print_hits(image, out, &scan::search_in(image, functions, query))
}

fn disp(
    image: &Image,
    values: &[u64],
    options: crate::disp::DispOptions,
    all: bool,
    within: Option<u64>,
    out: &mut dyn Write,
) -> Res {
    let one;
    let functions: &[Range<u64>] = match within {
        Some(addr) => {
            one = [function(image, addr)?];
            &one
        }
        None => &image.functions,
    };
    let hits = if image.metadata.arm64 {
        crate::arm64::search::disp(image, functions, values, options.write, options.lea)
    } else if options.stack {
        crate::disp::search(image, functions, values, options)
    } else {
        scan::search_disp(image, functions, values, options.write, options.lea, options.stride)
    };
    if !all {
        let plain: Vec<Hit> = hits.into_iter().map(|d| d.hit).collect();
        return print_hits(image, out, &plain);
    }
    let matched = crate::disp::summarize(hits, values);
    for summary in &matched {
        let counts: Vec<String> =
            summary.counts.iter().map(|(offset, count)| format!("{offset:#x}: {count}")).collect();
        let stack_note = if options.stack {
            let mut note = format!("  ; {} stack hits", summary.stack_hits);
            if !summary.anchors.is_empty() {
                let frames: Vec<String> = summary
                    .anchors
                    .iter()
                    .map(
                        |frame| {
                            if *frame < 0 { format!("-{:#x}", frame.unsigned_abs()) } else { format!("{frame:#x}") }
                        },
                    )
                    .collect();
                note.push_str("; anchors (entry rsp): ");
                note.push_str(&frames.join(", "));
            }
            note
        } else {
            String::new()
        };
        writeln!(
            out,
            "{:#x}..{:#x}  {} hits ({}){stack_note}",
            summary.function.start,
            summary.function.end,
            summary.count,
            counts.join(", ")
        )?;
    }
    writeln!(out, "{} functions", matched.len())?;
    Ok(())
}

fn stats(image: &Image, out: &mut dyn Write) -> Res {
    if let Some(il2cpp) = &image.metadata.il2cpp {
        crate::il2cpp::cli::stats(il2cpp, out)?;
    }
    let code: u64 = image.functions.iter().map(|f| f.end - f.start).sum();
    let largest = image.functions.iter().max_by_key(|f| f.end - f.start);
    if let Some(universal) = &image.metadata.universal {
        crate::macho::fat::describe(universal, out)?;
    }
    writeln!(out, "functions {}  code {code:#x} bytes", image.functions.len())?;
    if let Some(f) = largest {
        writeln!(out, "largest {:#x}..{:#x} ({:#x} bytes)", f.start, f.end, f.end - f.start)?;
    }
    writeln!(
        out,
        "pointers {}  imports {}  symbols {}",
        image.pointers.len(),
        image.imports.len(),
        image.symbols.len()
    )?;
    if image.metadata.adjusting_thunks > 0 {
        let count = image.metadata.adjusting_thunks;
        writeln!(out, "interface thunks {count} found between the functions (`sub rdi, N; jmp METHOD`)")?;
    }
    if image.metadata.scanned_pointers > 0 {
        writeln!(out, "pointers: function starts found in data (no relocations in a position-dependent executable)")?;
    }
    let locations = crate::locations::locations(image);
    let mut files: Vec<&str> = locations.iter().map(|l| l.file.as_str()).collect();
    files.sort_unstable();
    files.dedup();
    writeln!(out, "panic locations {}  source files {}", locations.len(), files.len())?;
    if let Some(debug) = &image.metadata.debug_info {
        let languages: Vec<String> =
            debug.languages.iter().map(|(language, functions)| format!("{language} {functions}")).collect();
        let plural = |count: usize| if count == 1 { "" } else { "s" };
        writeln!(
            out,
            "names from DWARF (no .symtab): {} unit{}, {} function{} ({})",
            debug.units,
            plural(debug.units),
            debug.functions,
            plural(debug.functions),
            languages.join(", ")
        )?;
        if let Some(producer) = &debug.producer {
            writeln!(out, "producer {}", producer.escape_debug())?;
        }
    }
    if image.metadata.rtti_names > 0 && image.metadata.pascal == crate::image_format::Pascal::Delphi {
        writeln!(
            out,
            "names from Delphi RTTI (the classes' method tables and virtual slots): {} methods",
            image.metadata.rtti_names
        )?;
    } else if image.metadata.rtti_names > 0 {
        writeln!(
            out,
            "names from Free Pascal RTTI (no .symtab, no DWARF): {} published and virtual methods",
            image.metadata.rtti_names
        )?;
    }
    if image.metadata.rtl_names > 0 {
        writeln!(out, "Delphi System helpers named by code shape (inferred): {}", image.metadata.rtl_names)?;
    }
    if let Some(table) = crate::debug_lines::unless_panic_locations(image, &locations, None) {
        let mut files = std::collections::BTreeSet::new();
        let mut rows = 0_usize;
        for (_, place) in table.rows() {
            rows += 1;
            files.insert(place.file);
        }
        writeln!(out, "line table rows {rows}  source files {}", files.len())?;
    }
    crate::provenance::cli::write_stats_summary(image, out)?;
    Ok(())
}

/// The `.symtab` name of the function starting at `start`, else its exported `.dynsym` name; the
/// `.dynsym` index is built once, on the first `.symtab` miss.
fn function_name(
    image: &Image,
    start: u64,
    dynamic: &mut Option<std::collections::BTreeMap<u64, String>>,
) -> Option<String> {
    use object::{Object, ObjectSymbol};
    if let Ok(index) = image.symbols.binary_search_by_key(&start, |(va, _)| *va) {
        return Some(image.symbols[index].1.clone());
    }
    let index = dynamic.get_or_insert_with(|| {
        let mut names = std::collections::BTreeMap::new();
        if let Ok(file) = object::File::parse(image.data.as_slice()) {
            for symbol in file.dynamic_symbols() {
                if symbol.kind() == object::SymbolKind::Text
                    && let Ok(name) = symbol.name()
                    && !name.is_empty()
                {
                    names.entry(symbol.address()).or_insert_with(|| name.to_owned());
                }
            }
        }
        names
    });
    index.get(&start).cloned()
}

fn func(image: &Image, addrs: &[u64], out: &mut dyn Write) -> Res {
    let mut dynamic = None;
    // The source line of each address, for a binary named by its DWARF.
    let one = match addrs {
        [addr] => image.function_at(*addr),
        _ => None,
    };
    let lines = image
        .metadata
        .debug_info
        .as_ref()
        .and_then(|_| crate::debug_lines::LineTable::read_within(image, one.as_ref()));
    let place = |addr: u64| {
        lines.as_ref().and_then(|table| table.at(addr)).map_or_else(String::new, |place| format!("  {place}"))
    };
    for &addr in addrs {
        match image.function_at(addr) {
            Some(f) => {
                write!(
                    out,
                    "{addr:#x}  in {:#x}..{:#x}  size {:#x}  offset {:#x}",
                    f.start,
                    f.end,
                    f.end - f.start,
                    addr - f.start
                )?;
                // Names come from the input file: control characters are escaped so each address
                // stays one line.
                let name = function_name(image, f.start, &mut dynamic)
                    .map_or_else(String::new, |name| format!("  {}", crate::names::shown(&name)));
                writeln!(out, "{name}{}", place(addr))?;
            }
            None => writeln!(out, "{addr:#x}  no function")?,
        }
    }
    Ok(())
}

fn refs(image: &Image, targets: &[String], back: u64, out: &mut dyn Write) -> Res {
    use crate::fmt_template::{MAX_TEXT_MATCHES, candidate_starts, verified};
    let mut spans: Vec<RangeInclusive<u64>> = Vec::new();
    // Text (or address) spans a rustc fmt template piece may hold: code loads the template start.
    let mut template_spans: Vec<(u64, u64)> = Vec::new();
    // Absolute addresses non-PIE code may hold as an immediate (#406).
    let mut immediates: Vec<u64> = Vec::new();
    for target in targets {
        if let Some(addr) = hex_address(target) {
            immediates.push(addr);
            spans.push(addr..=addr);
            template_spans.push((addr, addr.saturating_add(1)));
            continue;
        }
        let found = image.find(target.as_bytes());
        // Free Pascal and Delphi keep UnicodeString constants in UTF-16 (#340).
        let wide: Vec<u8> = target.encode_utf16().flat_map(u16::to_le_bytes).collect();
        let found_wide = if wide.is_empty() { Vec::new() } else { image.find(&wide) };
        // An IL2CPP game keeps its literals in global-metadata.dat; code reads each through a
        // data slot (#350).
        let literal_slots: Vec<(u64, &str)> = crate::il2cpp::il2cpp(image)
            .map(|il2cpp| {
                il2cpp
                    .literal_slots
                    .iter()
                    .filter_map(|&(slot, index)| Some((slot, il2cpp.metadata.literals.get(index)?.as_str())))
                    .filter(|(_, text)| text.contains(target.as_str()))
                    .collect()
            })
            .unwrap_or_default();
        if found.is_empty() && found_wide.is_empty() && literal_slots.is_empty() {
            writeln!(out, "text {target:?} not found")?;
        }
        for (slot, text) in &literal_slots {
            writeln!(out, "literal slot {slot:#x}  {text:?} (IL2CPP)")?;
            spans.push(*slot..=*slot);
        }
        for at in &found {
            writeln!(out, "text {at:#x}  {target:?}")?;
        }
        for at in &found_wide {
            writeln!(out, "text {at:#x}  {target:?} (UTF-16)")?;
        }
        spans.extend(windows(&found_wide, back));
        let units = target.encode_utf16().count();
        for &at in &found {
            immediates.extend(crate::imm_refs::text_targets(image, at, target.len()));
        }
        for &at in &found_wide {
            immediates.extend(crate::imm_refs::text_targets(image, at, units));
        }
        // A fmt template is recognized from x86-64 code only.
        if found.len() <= MAX_TEXT_MATCHES && !image.metadata.arm64 {
            let len = target.len() as u64;
            template_spans.extend(found.iter().map(|&at| (at, at.saturating_add(len))));
        }
        spans.extend(windows(&found, back));
    }
    let reach = reach(image, spans);
    for (place, target) in &reach.slots {
        writeln!(out, "slot {place:#x} -> {target:#x}")?;
    }
    let direct = reach.addresses.clone();
    let mut addresses = reach.addresses;
    addresses.extend(candidate_starts(&template_spans));
    addresses.sort_unstable();
    addresses.dedup();
    let (hits, candidates): (Vec<_>, Vec<_>) = scan::search(image, &Query::Ref(addresses))
        .into_iter()
        .partition(|hit| hit.memory.is_none_or(|m| direct.binary_search(&m).is_ok()));
    let mut rows: Vec<_> = hits
        .into_iter()
        .map(|hit| {
            let template = crate::fmt_template::template_of(image, &hit, &template_spans);
            (hit, template)
        })
        .collect();
    rows.extend(verified(image, candidates, &template_spans).into_iter().map(|(hit, t)| (hit, Some(t))));
    let known: std::collections::HashSet<u64> = rows.iter().map(|(hit, _)| hit.ip).collect();
    let by_immediate = crate::imm_refs::search(image, &immediates);
    rows.extend(by_immediate.into_iter().filter(|hit| !known.contains(&hit.ip)).map(|hit| (hit, None)));
    rows.sort_by_key(|(hit, _)| hit.ip);
    // For an address, what each instruction does with it; a hit through a slot reads the slot.
    let wanted: Vec<u64> = targets.iter().filter_map(|target| hex_address(target)).collect();
    let mut accesses = Vec::new();
    for (hit, template) in &rows {
        let access = hit.access.filter(|_| hit.memory.is_some_and(|address| wanted.contains(&address)));
        accesses.extend(access);
        let access = access.map_or_else(String::new, |access| format!("  ; {}", access.name()));
        let pieces = crate::pieces::hit_suffix(&reach.pieces, hit.memory);
        let template =
            template.map(|t| format!("  ; likely fmt template {:#x}, piece {}", t.start, t.piece)).unwrap_or_default();
        let name = crate::names::suffix(image, hit.function.start);
        writeln!(out, "{:#x}  in {:#x}{name}  {}{access}{pieces}{template}", hit.ip, hit.function.start, hit.text)?;
    }
    writeln!(out, "{} hits{}", rows.len(), crate::data_access::summary(&accesses))?;
    Ok(())
}

/// The calls of an import: through each PLT stub, and through its GOT slot.
fn import_callers(image: &Image, import: &crate::graph::ImportTargets, out: &mut dyn Write) -> Res {
    let stubs: Vec<String> = import.stubs.iter().map(|stub| format!("{stub:#x}")).collect();
    let slots: Vec<String> = import.slots.iter().map(|slot| format!("{slot:#x}")).collect();
    writeln!(
        out,
        "import {}: PLT {}; GOT slot {}",
        import.name,
        if stubs.is_empty() { "none".to_owned() } else { stubs.join(", ") },
        slots.join(", ")
    )?;
    writeln!(out, "branches")?;
    for &stub in &import.stubs {
        print_hits(image, out, &scan::search(image, &Query::Branch(stub)))?;
    }
    // The stubs' own jumps through the slot are not calls of the program.
    let through_slot: Vec<_> = scan::search(image, &Query::Ref(import.slots.clone()))
        .into_iter()
        .filter(|hit| !import.stubs.iter().any(|stub| (*stub..stub + 16).contains(&hit.ip)))
        .collect();
    writeln!(out, "through the GOT slot")?;
    print_hits(image, out, &through_slot)
}

fn callers(image: &Image, addr: u64, out: &mut dyn Write) -> Res {
    writeln!(out, "branches")?;
    print_hits(image, out, &scan::search(image, &Query::Branch(addr)))?;
    let reach = reach(image, std::iter::once(addr..=addr));
    for (place, _) in &reach.slots {
        writeln!(out, "slot {place:#x} -> {addr:#x}")?;
    }
    writeln!(out, "address taken")?;
    let mut taken = scan::search(image, &Query::Ref(reach.addresses));
    // Code linked at a fixed address passes a function as an immediate: `mov rdi, 0x401000`.
    taken.extend(crate::imm_refs::search(image, &[addr]));
    taken.sort_by_key(|hit| hit.ip);
    print_hits(image, out, &taken)
}

/// The jump-table arm of `tables` closest before `ip`: `(distance, table, indices, arm)`.
pub fn closest_arm(tables: &[Table], ip: u64) -> Option<(u64, &Table, Vec<usize>, u64)> {
    tables
        .iter()
        .filter_map(|table| {
            let indices = arm_indices(&table.arms, ip);
            let arm = table.arms[*indices.first()?];
            Some((ip - arm, table, indices, arm))
        })
        .min_by_key(|(distance, ..)| *distance)
}

fn error(image: &Image, text: &str, back: u64, out: &mut dyn Write) -> Res {
    let found = image.find(text.as_bytes());
    if found.is_empty() {
        return Err(format!("text {text:?} not found").into());
    }
    let reach = reach(image, windows(&found, back));
    let hits = scan::search(image, &Query::Ref(reach.addresses));
    let mut cache: HashMap<u64, Vec<Table>> = HashMap::new();
    for hit in &hits {
        let tables = cache.entry(hit.function.start).or_insert_with(|| tables(image, &hit.function));
        match closest_arm(tables, hit.ip) {
            Some((_, table, indices, arm)) => {
                let variants: Vec<String> = indices.iter().map(|i| format!("{i} ({i:#x})")).collect();
                writeln!(
                    out,
                    "{:#x}  in {:#x}{}  variant {}  table {:#x} (dispatch {:#x}, {} arms)  arm {arm:#x}",
                    hit.ip,
                    hit.function.start,
                    crate::names::suffix(image, hit.function.start),
                    variants.join(", "),
                    table.base,
                    table.dispatch,
                    table.arms.len()
                )?;
            }
            None => writeln!(
                out,
                "{:#x}  in {:#x}{}  no jump table  {}",
                hit.ip,
                hit.function.start,
                crate::names::suffix(image, hit.function.start),
                hit.text
            )?,
        }
    }
    writeln!(out, "{} references", hits.len())?;
    Ok(())
}

#[cfg(test)]
mod tests;
