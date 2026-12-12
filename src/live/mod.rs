/*
 * XRef — Live Linux procfs inspection and xref-aware memory scanning
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Stage L1–L2 live Linux process inspection (`maps`, `resolve`, `memscan`, `probe`).

#[cfg(any(target_os = "linux", test))]
pub mod classify;
pub mod cli;
#[cfg(any(target_os = "linux", test))]
pub mod memscan;
pub mod memscan_range;
#[cfg(any(target_os = "linux", test))]
pub mod probe;
pub mod procfs;
#[cfg(any(target_os = "linux", test))]
pub mod procparse;
#[cfg(test)]
mod tests;
#[cfg(all(test, target_os = "linux", target_arch = "x86_64"))]
mod tests_linux;
#[cfg(test)]
mod tests_review;
pub mod trace;
#[cfg(any(target_os = "linux", test))]
pub mod types;
pub mod watch;

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
pub use probe::filter::ValueFilter as ProfileValueFilter;
#[cfg(any(target_os = "linux", test))]
pub use probe::{fetch::parse_fetch_args as parse_profile_fetches, filter::parse_filters as parse_profile_filters};

use std::error::Error;
use std::io::Write;
use std::path::Path;
#[cfg(any(target_os = "linux", test))]
use std::time::Duration;

#[cfg(any(target_os = "linux", test))]
use crate::live::classify::resolve_address;
use crate::live::cli::LiveCommand;
#[cfg(any(target_os = "linux", test))]
use crate::live::cli::{LiveSubcommand, encode_values_le, format_bytes_hex};
#[cfg(any(target_os = "linux", test))]
use crate::live::memscan::{ScanConfig, scan_memory_pattern};
#[cfg(any(target_os = "linux", test))]
use crate::live::memscan_range::Pattern;
#[cfg(any(target_os = "linux", test))]
use crate::live::probe::{ProbeCliArgs, execute_probe, tracefs_cleanup::run_watchdog_entrypoint};
#[cfg(any(target_os = "linux", test))]
use crate::live::procfs::{open_process_mem, open_session, refresh_session_identity};
#[cfg(any(target_os = "linux", test))]
use crate::live::types::{
    ContextWord, ContextWordKind, HexAddr, MapsReport, MemscanReport, ProcessMeta, ResolveDirection, ResolveReport,
    SCHEMA_VERSION, ScanRange, ScanStatus, TOOL_NAME, TOOL_VERSION, format_signed_hex,
};
#[cfg(any(target_os = "linux", test))]
use crate::live::watch::{WatchCliArgs, execute_watch};

#[cfg(all(not(target_os = "linux"), not(test)))]
#[cfg_attr(not(target_os = "macos"), allow(unused_variables))]
pub fn run(bin: Option<&Path>, cmd: &LiveCommand, out: &mut dyn Write) -> Result<(), Box<dyn Error>> {
    cmd.validate()?;
    // macOS profiles a process with the system's `sample`.
    #[cfg(target_os = "macos")]
    if let crate::live::cli::LiveSubcommand::Profile(args) = &cmd.subcommand {
        return crate::profile::macos::run(bin, args, out);
    }
    if let Some(path) = bin {
        let _ = procfs::load_elf_image(path)?;
    }
    Err(format!("unsupported_platform: live Linux procfs inspection (pid {}) requires a Linux x86-64 host", cmd.pid())
        .into())
}

#[cfg(any(target_os = "linux", test))]
#[allow(clippy::too_many_lines)]
pub fn run(bin: Option<&Path>, cmd: &LiveCommand, out: &mut dyn Write) -> Result<(), Box<dyn Error>> {
    cmd.validate()?;
    match &cmd.subcommand {
        LiveSubcommand::Profile(args) => crate::profile::live_cli::run(bin, args, out)?,
        LiveSubcommand::Heap(args) => crate::profile::heap::run(bin, args, out)?,
        LiveSubcommand::Alloc(args) => crate::profile::alloc::run(bin, args, out)?,
        LiveSubcommand::Sched(args) => crate::profile::sched::run(bin, args, out)?,
        LiveSubcommand::Stat(args) => crate::profile::stat::run(args, out)?,
        LiveSubcommand::Trace(args) => {
            let interrupted = register_interrupt_flag()?;
            crate::live::trace::execute_trace(bin, args, Some(&interrupted), out)?;
        }
        LiveSubcommand::Maps { pid, force_bin, json } => {
            let session = open_session(*pid, bin, *force_bin)?;
            let report = MapsReport {
                schema_version: SCHEMA_VERSION,
                tool: TOOL_NAME,
                tool_version: TOOL_VERSION,
                operation: "live_maps",
                process: session.process,
                regions: session.regions,
            };
            if *json {
                serde_json::to_writer(&mut *out, &report)?;
                writeln!(out)?;
            } else {
                write_maps_table(&report, out)?;
            }
        }
        LiveSubcommand::Resolve { pid, force_bin, json, addrs } => {
            let mut session = open_session(*pid, bin, *force_bin)?;
            let addresses = addrs
                .iter()
                .map(|&addr| resolve_address(&session.image, session.process.pie_slide, &session.regions, addr))
                .collect();
            refresh_session_identity(&mut session);
            let report = ResolveReport {
                schema_version: SCHEMA_VERSION,
                tool: TOOL_NAME,
                tool_version: TOOL_VERSION,
                operation: "live_resolve",
                process: session.process,
                addresses,
            };
            if *json {
                serde_json::to_writer(&mut *out, &report)?;
                writeln!(out)?;
            } else {
                write_resolve_table(&report, out)?;
            }
        }
        LiveSubcommand::Memscan { .. } => {
            run_memscan_subcommand(bin, &cmd.subcommand, out)?;
        }
        LiveSubcommand::Probe {
            pid,
            backend,
            count: _,
            callers,
            regs,
            duration_ms,
            heartbeat_ms,
            group_by,
            json_lines,
            mark_file,
            mark_regex,
            max_events,
            fetch,
            filter,
            every,
            first,
            until_hits,
            force_bin,
            json,
            addrs,
        } => {
            // SIGINT/SIGTERM end the observation through the loops' cancel flag so the report (and
            // --group-by histogram) is still printed; a later second signal terminates, and the
            // tracefs watchdog removes probes if the process dies.
            let interrupted = register_interrupt_flag()?;
            let tracefs_only = !fetch.is_empty()
                || !filter.is_empty()
                || *every != 1
                || first.is_some()
                || until_hits.is_some()
                || mark_file.is_some();
            let args = ProbeCliArgs {
                pid: *pid,
                backend: crate::live::cli::resolve_probe_backend(*backend, tracefs_only),
                addrs,
                capture: crate::live::probe::ProbeCapture { callers: *callers, regs: *regs },
                duration_ms: *duration_ms,
                heartbeat_ms: *heartbeat_ms,
                group_by: group_by.as_deref(),
                mark_file: mark_file.as_deref(),
                mark_regex: mark_regex.as_deref(),
                // Unbounded runs end on --until-hits, target exit or a signal, not on a default cap.
                max_events: max_events.unwrap_or(if *duration_ms == 0 {
                    usize::MAX
                } else {
                    crate::live::cli::DEFAULT_MAX_PROBE_EVENTS
                }),
                fetch,
                filter,
                every: *every,
                first: *first,
                until_hits: *until_hits,
                force_bin: *force_bin,
                json: *json,
                json_lines: *json_lines,
                cancel: Some(&interrupted),
            };
            execute_probe(bin, &args, out)?;
        }
        LiveSubcommand::Watch {
            pid,
            len,
            access,
            regs,
            duration_ms,
            heartbeat_ms,
            arm_at,
            max_events,
            max_samples,
            value_range,
            json_lines,
            force_bin,
            json,
            follow,
            addrs,
        } => {
            // A signal ends the observation and still prints the report, as for `live probe`.
            let interrupted = register_interrupt_flag()?;
            let keep = crate::live::watch::samples::SampleKeep {
                max: *max_samples,
                value_range: value_range.as_deref().and_then(|r| Some((*r.first()?, *r.get(1)?))),
                stream: *json_lines,
            };
            let args = WatchCliArgs {
                keep,
                pid: *pid,
                addrs,
                follow,
                len_bytes: *len,
                access: *access,
                regs: *regs,
                duration_ms: *duration_ms,
                // Unbounded runs end on target exit or a signal, not on a default cap.
                max_events: max_events.unwrap_or(if *duration_ms == 0 {
                    usize::MAX
                } else {
                    crate::live::cli::DEFAULT_MAX_PROBE_EVENTS
                }),
                force_bin: *force_bin,
                json: *json,
                heartbeat_ms: *heartbeat_ms,
                arm_at: *arm_at,
                cancel: Some(&interrupted),
            };
            execute_watch(bin, &args, out)?;
        }
        LiveSubcommand::TracefsWatchdog { tracefs_root, instance, events, parent_test_hold } => {
            run_watchdog_entrypoint(tracefs_root, instance, events, *parent_test_hold);
        }
    }
    Ok(())
}

/// A repeat of the stop signal within this window is the same request delivered twice, for
/// example by `pkill -f` matching both `sudo` and xref, with `sudo` relaying its copy.
#[cfg(any(target_os = "linux", test))]
const DUPLICATE_SIGNAL_WINDOW: std::time::Duration = std::time::Duration::from_millis(500);

/// What a SIGINT/SIGTERM does, given how long ago the first one arrived.
#[cfg(any(target_os = "linux", test))]
#[derive(Debug, PartialEq, Eq)]
enum SignalAction {
    /// The first signal: end the observation and print the report.
    Stop,
    /// A copy of the first signal: ignored.
    Duplicate,
    /// A later signal: exit at once.
    Exit,
}

#[cfg(any(target_os = "linux", test))]
fn signal_action(since_first: Option<std::time::Duration>) -> SignalAction {
    match since_first {
        None => SignalAction::Stop,
        Some(elapsed) if elapsed < DUPLICATE_SIGNAL_WINDOW => SignalAction::Duplicate,
        Some(_) => SignalAction::Exit,
    }
}

/// SIGINT/SIGTERM set the returned flag so the observation loop ends and prints its report; a
/// signal repeated within `DUPLICATE_SIGNAL_WINDOW` is ignored, a later one exits at once.
#[cfg(any(target_os = "linux", test))]
pub fn register_interrupt_flag() -> std::io::Result<std::sync::Arc<std::sync::atomic::AtomicBool>> {
    let interrupted = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    #[cfg(target_os = "linux")]
    {
        let mut signals =
            signal_hook::iterator::Signals::new([signal_hook::consts::SIGINT, signal_hook::consts::SIGTERM])?;
        let flag = std::sync::Arc::clone(&interrupted);
        std::thread::Builder::new().name("xref-signals".to_owned()).spawn(move || {
            let mut first: Option<std::time::Instant> = None;
            for _ in signals.forever() {
                match signal_action(first.map(|t| t.elapsed())) {
                    SignalAction::Stop => {
                        first = Some(std::time::Instant::now());
                        flag.store(true, std::sync::atomic::Ordering::SeqCst);
                    }
                    SignalAction::Duplicate => {}
                    SignalAction::Exit => std::process::exit(130),
                }
            }
        })?;
    }
    Ok(interrupted)
}

#[cfg(test)]
mod signal_tests {
    use std::time::Duration;

    use super::{SignalAction, signal_action};

    #[test]
    fn a_relayed_copy_of_the_stop_signal_is_ignored_and_a_later_one_exits() {
        assert_eq!(signal_action(None), SignalAction::Stop);
        // `pkill -f` hitting sudo and xref: sudo's relayed copy arrives within milliseconds.
        assert_eq!(signal_action(Some(Duration::from_millis(3))), SignalAction::Duplicate);
        assert_eq!(signal_action(Some(Duration::from_millis(2000))), SignalAction::Exit);
    }
}

#[cfg(any(target_os = "linux", test))]
fn run_memscan_subcommand(bin: Option<&Path>, sub: &LiveSubcommand, out: &mut dyn Write) -> Result<(), Box<dyn Error>> {
    let LiveSubcommand::Memscan {
        pid,
        align,
        before_words,
        after_words,
        max_hits,
        max_bytes,
        timeout_ms,
        force_bin,
        json,
        range,
        width,
        values,
    } = sub
    else {
        return Ok(());
    };
    let range = match range.as_deref() {
        Some(&[lo, hi]) => Some(crate::live::memscan_range::ValueRange::new(lo, hi, *width)?),
        _ => None,
    };
    let mut session = open_session(*pid, bin, *force_bin)?;
    let mem_file = open_process_mem(*pid, session.process.starttime_ticks)?;
    let needle = encode_values_le(values);
    let pattern = range.map_or(Pattern::Bytes(&needle), Pattern::Range);
    let cfg = ScanConfig {
        align: *align,
        before_words: *before_words,
        after_words: *after_words,
        max_hits: *max_hits,
        max_bytes: *max_bytes,
        timeout: Duration::from_millis(*timeout_ms),
    };
    let outcome = scan_memory_pattern(
        &mem_file,
        &session.image,
        session.process.pie_slide,
        &session.regions,
        pattern,
        &cfg,
        None,
    )?;
    refresh_session_identity(&mut session);
    let report = MemscanReport {
        schema_version: SCHEMA_VERSION,
        tool: TOOL_NAME,
        tool_version: TOOL_VERSION,
        operation: "live_memscan",
        process: session.process,
        needle_hex: format_bytes_hex(&needle),
        range: range.map(|r| ScanRange { lo: HexAddr(r.lo), hi: HexAddr(r.hi), width: r.width }),
        align: *align,
        elapsed_ms: outcome.elapsed_ms,
        regions_scanned: outcome.regions_scanned,
        regions_skipped: outcome.regions_skipped,
        bytes_scanned: outcome.bytes_scanned,
        unreadable_ranges: outcome.unreadable_ranges,
        stop_reason: outcome.stop_reason,
        hits: outcome.hits,
    };
    if *json {
        serde_json::to_writer(&mut *out, &report)?;
        writeln!(out)?;
    } else {
        write_memscan_table(&report, out)?;
    }
    Ok(())
}

#[cfg(any(target_os = "linux", test))]
fn write_process_header(proc_meta: &ProcessMeta, out: &mut dyn Write) -> std::io::Result<()> {
    writeln!(
        out,
        "pid {}  starttime {}  match {}  pie_slide {}  alive {}  changed {}",
        proc_meta.pid,
        proc_meta.starttime_ticks,
        proc_meta.binary_match.as_str(),
        format_signed_hex(proc_meta.pie_slide),
        proc_meta.pid_alive_after,
        proc_meta.process_changed,
    )?;
    for warning in &proc_meta.warnings {
        writeln!(out, "warning: {warning}")?;
    }
    Ok(())
}

#[cfg(any(target_os = "linux", test))]
fn write_maps_table(report: &MapsReport, out: &mut dyn Write) -> std::io::Result<()> {
    write_process_header(&report.process, out)?;
    let mut scannable = 0_usize;
    for r in &report.regions {
        if r.scan_status == ScanStatus::ScannableRwp {
            scannable += 1;
        }
        let tag = if r.is_target_image { "target" } else { "-" };
        let path = r.pathname.as_deref().unwrap_or("[anon]");
        writeln!(
            out,
            "{:#014x}..{:#014x}  {}  off {:#010x}  {:26}  {:6}  {path}",
            r.start.0,
            r.end.0,
            r.perms,
            r.offset.0,
            r.scan_status.as_str(),
            tag,
        )?;
    }
    writeln!(out, "{} regions ({scannable} scannable_rwp)", report.regions.len())
}

#[cfg(any(target_os = "linux", test))]
fn write_resolve_table(report: &ResolveReport, out: &mut dyn Write) -> std::io::Result<()> {
    write_process_header(&report.process, out)?;
    for entry in &report.addresses {
        if entry.direction == ResolveDirection::Unmapped {
            writeln!(out, "{:#x}  unmapped", entry.input.0)?;
            continue;
        }
        let s_str = entry.static_va.map_or_else(|| "-".to_owned(), |v| format!("{:#x}", v.0));
        let r_str = entry.runtime_va.map_or_else(|| "-".to_owned(), |v| format!("{:#x}", v.0));
        let f_str = if entry.in_bss {
            "bss".to_owned()
        } else {
            entry.file_offset.map_or_else(|| "-".to_owned(), |v| format!("{:#x}", v.0))
        };
        let sym = entry.symbol.as_deref().unwrap_or("-");
        let reg = entry.region.as_deref().unwrap_or("-");
        writeln!(
            out,
            "{:#x}  {:17}  static {s_str}  runtime {r_str}  file {f_str}  sym {sym}  {reg}",
            entry.input.0,
            entry.direction.as_str(),
        )?;
    }
    Ok(())
}

#[cfg(any(target_os = "linux", test))]
fn write_memscan_table(report: &MemscanReport, out: &mut dyn Write) -> std::io::Result<()> {
    write_process_header(&report.process, out)?;
    let looked_for = report.range.map_or_else(
        || format!("needle {}", report.needle_hex),
        |r| format!("range [{:#x}, {:#x}) width {}", r.lo.0, r.hi.0, r.width),
    );
    writeln!(
        out,
        "{looked_for}  align {}  elapsed {}ms  regions {}/{}  bytes {:#x}  unreadable {}  stop {}  hits {}",
        report.align,
        report.elapsed_ms,
        report.regions_scanned,
        report.regions_scanned + report.regions_skipped,
        report.bytes_scanned,
        report.unreadable_ranges,
        report.stop_reason.as_str(),
        report.hits.len(),
    )?;
    for hit in &report.hits {
        let trunc_note = if hit.window_truncated { "  [window_truncated]" } else { "" };
        let value_note = hit.value.map_or_else(String::new, |v| format!("  value {:#x}", v.0));
        writeln!(out, "hit {:#x}  {}{value_note}{trunc_note}", hit.runtime_va.0, hit.region)?;
        for word in &hit.context {
            write_context_word_line(word, out)?;
        }
    }
    Ok(())
}

#[cfg(any(target_os = "linux", test))]
fn write_context_word_line(word: &ContextWord, out: &mut dyn Write) -> std::io::Result<()> {
    let mark = if word.is_match { '*' } else { ' ' };
    let rel = format_signed_hex(word.relative_offset);
    let val_str = word.value.map_or_else(|| "<unreadable>      ".to_owned(), |v| format!("{:#018x}", v.0));
    let detail = match word.kind {
        ContextWordKind::CodePtr => {
            let fn_s = word.target_function.map_or_else(|| "-".to_owned(), |f| format!("{:#x}", f.0));
            let off_s = word.function_offset.unwrap_or(0);
            let sym = word.symbol.as_deref().unwrap_or("-");
            format!("fn {fn_s}+{off_s:#x}  {sym}")
        }
        ContextWordKind::RelroPtrCandidate => {
            let targets: Vec<String> = word.candidate_targets.iter().map(|t| format!("{:#x}", t.0)).collect();
            format!("candidates [{}]", targets.join(", "))
        }
        ContextWordKind::StaticDataPtr => {
            let prev = word.static_ascii_preview.as_deref().unwrap_or("");
            if prev.is_empty() { String::new() } else { format!("{prev:?}") }
        }
        ContextWordKind::ExecMappingPtr
        | ContextWordKind::HeapPtr
        | ContextWordKind::StackPtr
        | ContextWordKind::AnonPtr
        | ContextWordKind::MappedPtr => word.target_region.clone().unwrap_or_default(),
        ContextWordKind::Scalar | ContextWordKind::Unreadable => String::new(),
    };
    writeln!(out, "  {rel:>6}{mark} {:#018x}  {val_str}  {:19}  {detail}", word.runtime_va.0, word.kind.as_str())
}
pub mod cli_validate;
