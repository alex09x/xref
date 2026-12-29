/*
 * xref — Ultra blazing fast cross-references of an x86-64 ELF binary
 * Copyright (c) 2026 Alexander Panasenko
 *
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! xref: ultra blazing fast cross-references of an x86-64 ELF binary. Every query decodes all
//! functions (exact `.eh_frame` ranges) on every core, so no index is kept or cached.

mod abi;
mod abs_pointers;
mod adjust_thunks;
mod api;
mod args;
mod arm64;
mod bit_ops;
mod brackets;
mod byte_result;
mod c;
mod c_step;
mod c_types;
mod call_floats;
mod call_order;
mod call_regs;
mod callargs;
mod callee_meta;
mod caller_ret;
mod calls;
mod card;
mod carry_alu;
mod carry_cond;
mod cfg;
mod changes;
mod chrono_ms;
mod cli;
mod commands;
mod cond;
mod const_bytes;
mod const_tests;
mod const_value;
mod data;
mod data_access;
mod debug_info;
mod debug_lines;
mod diffc;
mod disp;
mod divide;
mod do_names;
mod dotnet;
mod dump;
mod emu;
mod errors_table;
mod expr;
mod field_daemon;
mod field_result_cache;
mod fields_c;
mod find;
mod float_alu;
mod float_inline;
mod fmt_template;
mod fpu;
mod frame_alias;
mod get_or_compute;
mod globals;
mod globals_c;
mod goto_elim;
mod graph;
mod i386;
mod idents;
mod il2cpp;
mod image;
mod image_format;
mod imm_refs;
mod import_arity;
mod inline;
mod inline_frames;
mod inlined_calls;
mod joined_flags;
mod kept_flags;
mod layout;
mod layout_fmt;
mod listing;
mod literal_len;
mod live;
mod locations;
mod loop_region;
mod loop_shape;
mod loops;
mod macho;
mod matching;
mod matching_cli;
mod mcp;
mod members;
mod names;
mod notice;
mod only_paths;
mod opposite;
mod origin;
mod outgoing;
mod pascal;
mod passed_bytes;
mod pe;
mod pieces;
mod private_cache;
mod profile;
mod prologue;
mod provenance;
mod reach;
mod recovered_cache;
mod reduce;
mod relr;
mod result_bits;
mod return_stubs;
mod route;
mod runtime;
mod saves;
mod scan;
mod schema;
mod serde_fields;
mod sig;
mod simple_regex;
mod simplify;
mod slice;
mod slice_parse;
mod source;
mod ssa_cfg;
mod ssa_inline;
mod ssa_webs;
mod stack_anchors;
mod stack_args;
mod stack_frame;
mod stack_numbers;
mod stack_pointer;
mod string_ops;
mod tables;
#[cfg(test)]
mod tests;
mod text_lines;
mod trace_analysis;
mod trace_frontend;
mod twins;
mod type_facts;
mod type_prop;
mod unrotate;
mod variant;
mod variant_names;
mod vtables;
mod wide_alu;
mod wide_slots;
mod widths;
mod xmm_live;

use std::io::{self, BufWriter, ErrorKind, Write};
use std::process::ExitCode;
use std::time::Instant;

use clap::{CommandFactory, Parser, error::ErrorKind as ClapErrorKind};

use crate::cli::Cli;
use crate::image::Image;

/// Whether `error` is a write to a pipe its reader closed. A JSON writer wraps the error of the
/// stream it writes to.
fn broken_pipe(error: &(dyn std::error::Error + 'static)) -> bool {
    let written = error.downcast_ref::<io::Error>().map(io::Error::kind);
    let as_json = || error.downcast_ref::<serde_json::Error>().and_then(serde_json::Error::io_error_kind);
    written.or_else(as_json) == Some(ErrorKind::BrokenPipe)
}

/// Runs a command that `main` hands over before it loads a `--bin`, and turns its result into
/// the exit code. A reader that closed the pipe is no failure.
fn finish(run: impl FnOnce(&mut BufWriter<io::StdoutLock<'static>>) -> commands::Res) -> ExitCode {
    let mut out = BufWriter::new(io::stdout().lock());
    match run(&mut out).and_then(|()| Ok(out.flush()?)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) if broken_pipe(error.as_ref()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("xref: {error}");
            ExitCode::FAILURE
        }
    }
}

/// The stack the command runs on. The analyses recurse over control flow and expressions, and a
/// large function needs more than the 8 MiB a main thread gets (#357); the stack is reserved, not
/// committed, so an ordinary function costs nothing more.
const COMMAND_STACK: usize = 512 << 20;
/// The stack of each of rayon's worker threads, which decompile functions in parallel.
const WORKER_STACK: usize = 64 << 20;

fn main() -> ExitCode {
    // Only fails when a global pool already exists, which then keeps its stacks.
    let _ = rayon::ThreadPoolBuilder::new().stack_size(WORKER_STACK).build_global();
    // Without a thread, the command runs here; a panic was already reported by the panic hook.
    std::thread::Builder::new()
        .name("xref".to_owned())
        .stack_size(COMMAND_STACK)
        .spawn(run)
        .map_or_else(|_| run(), |command| command.join().unwrap_or(ExitCode::FAILURE))
}

fn run() -> ExitCode {
    let cli = Cli::parse();
    macho::fat::set_arch(cli.arch.clone());
    #[cfg(not(windows))]
    if let cli::Command::Live(cmd) = &cli.command {
        return finish(|out| live::run(cli.bin.as_deref(), cmd, out));
    }
    if let cli::Command::Changes(args) = &cli.command {
        return finish(|out| changes::run(args, out));
    }
    if let cli::Command::Stat(command) = &cli.command {
        return finish(|out| profile::stat::run_offline(command, out));
    }
    let Some(bin) = cli.bin.as_deref() else {
        Cli::command()
            .error(
                ClapErrorKind::MissingRequiredArgument,
                "the following required arguments were not provided:\n  --bin <BIN>",
            )
            .exit();
    };
    if let Some(code) = run_mcp(&cli.command, bin) {
        return code;
    }
    if let cli::Command::Query { request } = &cli.command {
        let mut out = BufWriter::new(io::stdout().lock());
        return match api::run_cli(bin, request, &mut out) {
            Ok(true) => ExitCode::SUCCESS,
            Ok(false) => ExitCode::FAILURE,
            Err(error) if error.kind() == ErrorKind::BrokenPipe => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("xref: {error}");
                ExitCode::FAILURE
            }
        };
    }
    let started = Instant::now();
    // A cached or served `field` answer was read from the default slice; `--arch` reads afresh.
    let is_field = matches!(cli.command, cli::Command::Field { .. }) && cli.arch.is_none();
    let result_cache = is_field.then(|| field_result_cache::path_for(bin)).flatten();
    // An apphost's bundle is listed from its manifest; other members need the image (#411, #412).
    if let cli::Command::Members { out: dir, clear_cache } = &cli.command {
        if *clear_cache {
            return finish(|out| members::clear_cache(bin, out));
        }
        if dotnet::bundle::has_bundle(bin) {
            return finish(|out| dotnet::bundle::run_members(bin, dir.as_deref(), out));
        }
    }
    if let Some(code) = field_shortcut(&cli.command, bin, result_cache.as_deref(), started) {
        return code;
    }
    // `deps`, `data` and `run` read sections and segments only; they work without unwind tables.
    let sections_only =
        matches!(cli.command, cli::Command::Deps(_) | cli::Command::Data { .. } | cli::Command::Run { .. });
    // Profile commands also read arm64 Mach-O images (for attribution, without disassembly).
    let profile = matches!(cli.command, cli::Command::Profile { .. });
    let loaded = if sections_only {
        Image::load_without_functions(bin)
    } else if profile {
        Image::load_for_profile(bin)
    } else {
        Image::load(bin)
    };
    let result = loaded.and_then(|image| {
        image.set_process_mode();
        let loaded = started.elapsed();
        let mut out = BufWriter::new(io::stdout().lock());
        if let Some(path) = &result_cache {
            let mut report = Vec::new();
            commands::run(&image, cli.command, &mut report)?;
            out.write_all(&report)?;
            out.flush()?;
            if field_result_cache::cacheable(&report) {
                field_result_cache::store(path, &report);
            }
            field_daemon::spawn_after(bin, started.elapsed());
        } else if is_field {
            run_loaded(&image, bin, cli.command, &mut out)?;
            out.flush()?;
            field_daemon::spawn_after(bin, started.elapsed());
        } else {
            run_loaded(&image, bin, cli.command, &mut out)?;
            out.flush()?;
        }
        eprintln!("xref: load {loaded:.1?}, total {:.1?}", started.elapsed());
        Ok(())
    });
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) if error.downcast_ref::<io::Error>().is_some_and(|e| e.kind() == ErrorKind::BrokenPipe) => {
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("xref: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run_mcp(command: &cli::Command, bin: &std::path::Path) -> Option<ExitCode> {
    let cli::Command::Mcp { compact, .. } = command else { return None };
    #[cfg(not(windows))]
    let allow_live_pid = match command {
        cli::Command::Mcp { allow_live_pid, .. } => *allow_live_pid,
        _ => None,
    };
    #[cfg(windows)]
    let allow_live_pid = None;
    Some(match mcp::serve_with_options(bin, allow_live_pid, *compact) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) if error.downcast_ref::<io::Error>().is_some_and(|e| e.kind() == ErrorKind::BrokenPipe) => {
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("xref: {error}");
            ExitCode::FAILURE
        }
    })
}

/// Answer without loading the image when possible: run the hidden field daemon, replay a stored
/// report for an identical `field` command, or let a running field daemon answer it.
fn field_shortcut(
    command: &cli::Command,
    bin: &std::path::Path,
    result_cache: Option<&std::path::Path>,
    started: Instant,
) -> Option<ExitCode> {
    #[cfg(unix)]
    if matches!(command, cli::Command::FieldDaemon) {
        return Some(match field_daemon::run(bin) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("xref: {error}");
                ExitCode::FAILURE
            }
        });
    }
    if !matches!(command, cli::Command::Field { .. }) {
        return None;
    }
    if let Some(report) = result_cache.and_then(field_result_cache::load) {
        return Some(replay_cached_report(&report, started));
    }
    let report = field_daemon::query(bin)?;
    if let Some(path) = result_cache
        && field_result_cache::cacheable(&report)
    {
        field_result_cache::store(path, &report);
    }
    Some(replay_report(&report, started, "field daemon"))
}

/// Write a report replayed from the `field` result cache.
fn replay_cached_report(report: &[u8], started: Instant) -> ExitCode {
    replay_report(report, started, "cached result")
}

/// Write a `field` report produced elsewhere (result cache or field daemon).
fn replay_report(report: &[u8], started: Instant, source: &str) -> ExitCode {
    let mut out = io::stdout().lock();
    match out.write_all(report).and_then(|()| out.flush()) {
        Ok(()) => {
            eprintln!("xref: {source}, total {:.1?}", started.elapsed());
            ExitCode::SUCCESS
        }
        Err(error) if error.kind() == ErrorKind::BrokenPipe => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("xref: {error}");
            ExitCode::FAILURE
        }
    }
}

/// Run an image command that writes to `out`.
fn run_loaded(
    image: &Image,
    bin: &std::path::Path,
    command: cli::Command,
    out: &mut dyn Write,
) -> Result<(), Box<dyn std::error::Error>> {
    if image.metadata.arm64 && matches!(command, cli::Command::Symbolize(_) | cli::Command::Edges { .. }) {
        return Err(arm64::unsupported().into());
    }
    if image.metadata.i386 && !i386::supports(&command) {
        return Err(i386::unsupported().into());
    }
    match command {
        cli::Command::Symbolize(args) => trace_frontend::cli::symbolize(image, &bin.to_string_lossy(), &args, out)?,
        cli::Command::Edges { command } => trace_frontend::cli::edges(image, &bin.to_string_lossy(), &command, out)?,
        cli::Command::Profile { command } => profile::offline_cli::run(image, bin, command, out)?,
        command => commands::run(image, command, out)?,
    }
    Ok(())
}
