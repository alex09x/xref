/*
 * XRef — Stage L3 hardware data watchpoints (`DR0`–`DR3`) command orchestration and rendering
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Stage L3 `xref live watch`: hardware data watchpoints (`HW_BREAKPOINT_W` / `HW_BREAKPOINT_RW`),
//! cached per-FDE post-execution `trap_ip` attribution to candidate linear-predecessor store/read
//! instructions, candidate store-operand decoding via `PERF_SAMPLE_REGS_INTR`, before/after
//! `/proc/<pid>/mem` snapshots, and `--follow` dependent watches with rebind/disarm transitions.

#[cfg(any(target_os = "linux", test))]
pub mod arm;
#[cfg(any(target_os = "linux", test))]
pub mod budget;
#[cfg(any(target_os = "linux", test))]
pub mod perf;
#[cfg(any(target_os = "linux", test))]
pub mod perf_stream;
pub mod rebind;
#[cfg(any(target_os = "linux", test))]
pub mod rebind_runtime;
#[cfg(any(target_os = "linux", test))]
pub mod samples;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_rebind;
#[cfg(any(target_os = "linux", test))]
pub mod types;
#[cfg(any(target_os = "linux", test))]
pub mod validate;
#[cfg(any(target_os = "linux", test))]
pub mod writer;

#[cfg(any(target_os = "linux", test))]
use std::error::Error;
#[cfg(any(target_os = "linux", test))]
use std::io::Write;
#[cfg(any(target_os = "linux", test))]
use std::path::Path;
#[cfg(any(target_os = "linux", test))]
use std::time::Duration;

#[cfg(any(target_os = "linux", test))]
use crate::live::cli::{MAX_WATCHES_PER_SESSION, WatchAccessMode, WatchLen};
#[cfg(any(target_os = "linux", test))]
use crate::live::memscan::ReadAt;
#[cfg(any(target_os = "linux", test))]
use crate::live::probe::types::{LostEvents, ProbeObservation, ProbeStopReason, ThreadCoverage};
#[cfg(any(target_os = "linux", test))]
use crate::live::procfs::{open_process_mem, open_session};
#[cfg(any(target_os = "linux", test))]
use crate::live::types::{HexAddr, ProcessMeta, SCHEMA_VERSION, TOOL_NAME, TOOL_VERSION, format_signed_hex};
#[cfg(any(target_os = "linux", test))]
use crate::live::watch::perf::{WatchRunConfig, run_perf_watch};
#[cfg(any(target_os = "linux", test))]
use crate::live::watch::perf_stream::{WatchAccumulator, WatchDrainCtx};
#[cfg(any(target_os = "linux", test))]
use crate::live::watch::rebind::DependentWatchResult;
#[cfg(any(target_os = "linux", test))]
use crate::live::watch::rebind_runtime::prepare_dependent_watches;
#[cfg(any(target_os = "linux", test))]
use crate::live::watch::types::{
    WATCH_SNAPSHOT_CAVEAT, WatchReport, WatchTargetResult, WatchTargetSpec, WriterSiteEntry, WrittenValueRecovery,
    build_watch_capabilities,
};
#[cfg(any(target_os = "linux", test))]
use crate::live::watch::validate::{read_watch_scalar, validate_session_for_watch, validate_watch_targets};

#[cfg(any(target_os = "linux", test))]
pub struct WatchCliArgs<'a> {
    pub pid: u32,
    pub addrs: &'a [u64],
    pub follow: &'a [String],
    pub len_bytes: WatchLen,
    pub access: WatchAccessMode,
    pub regs: bool,
    pub duration_ms: u64,
    pub max_events: usize,
    pub force_bin: bool,
    pub json: bool,
    /// Which accepted hits are kept as samples (and streamed with `--json-lines`).
    pub keep: samples::SampleKeep,
    pub heartbeat_ms: Option<u64>,
    /// `--arm-at` code address, static or runtime.
    pub arm_at: Option<u64>,
    /// Set by SIGINT/SIGTERM; ends the observation with the full report.
    pub cancel: Option<&'a std::sync::atomic::AtomicBool>,
}

#[cfg(any(target_os = "linux", test))]
pub fn execute_watch(bin: Option<&Path>, args: &WatchCliArgs<'_>, out: &mut dyn Write) -> Result<(), Box<dyn Error>> {
    let mut session = open_session(args.pid, bin, args.force_bin)?;
    validate_session_for_watch(&session)?;
    let mut cfg = WatchRunConfig {
        duration: Duration::from_millis(args.duration_ms),
        max_events: args.max_events,
        want_regs: args.regs,
        cancel: args.cancel,
        keep: args.keep,
        heartbeat_ms: args.heartbeat_ms,
    };
    // `--arm-at` waits before the targets are resolved, so an object mapped or initialised by the
    // code leading up to the arm address is validated, snapshotted and followed as it is then.
    let mut arm_result = None;
    let mut arm_wait_ms = 0;
    if let Some(input) = args.arm_at {
        let target = arm::resolve_arm_target(&session, input)?;
        // Refuse now rather than once the arm address has run and the moment has passed.
        let follow_slots = args
            .follow
            .iter()
            .map(|raw| rebind::parse_follow_spec(raw, args.len_bytes, args.access).map(|d| d.hardware_slots_required()))
            .sum::<Result<usize, String>>()?;
        budget::check_before_arm(args.pid, args.addrs.len() + follow_slots)?;
        match arm::arm_session(&mut session, target, &mut cfg)? {
            Ok(after_ms) => {
                arm_result = Some(arm::WatchArmResult::new(target, Some(after_ms)));
                arm_wait_ms = after_ms;
            }
            Err((stop_reason, elapsed_ms)) => {
                let ctx = WatchDrainCtx::with_dependent(
                    args.pid,
                    0,
                    0,
                    args.regs,
                    &[],
                    Vec::new(),
                    std::collections::BTreeSet::new(),
                );
                let mut observation = finalize_watch_observation(&ctx, &cfg, 0, elapsed_ms, stop_reason);
                observation.duration_requested_ms = args.duration_ms;
                let mut report = build_watch_report_with_dependent(
                    session.process,
                    observation,
                    Vec::new(),
                    Vec::new(),
                    args.regs,
                    false,
                );
                report.arm = Some(arm::WatchArmResult::new(target, None));
                return emit_watch_report(&report, args, out);
            }
        }
    }
    let mem_file = open_process_mem(args.pid, session.process.starttime_ticks).ok();
    let mem_reader: Option<&dyn ReadAt> = mem_file.as_ref().map(|f| f as &dyn ReadAt);

    let specs = validate_watch_targets(
        &session.image,
        session.process.pie_slide,
        &session.regions,
        args.addrs,
        args.len_bytes,
        args.access,
        mem_reader,
    )?;
    let dependent = prepare_dependent_watches(
        (&session.image, session.process.pie_slide, &session.regions),
        (args.follow, args.len_bytes, args.access),
        specs.len(),
        mem_reader,
    )?;
    let total_slots = specs.len() + dependent.iter().map(|d| d.spec.hardware_slots_required()).sum::<usize>();
    if total_slots == 0 || total_slots > MAX_WATCHES_PER_SESSION {
        return Err(format!(
            "watch requires 1..={MAX_WATCHES_PER_SESSION} total hardware watchpoint slots across <ADDR> and --follow (requested {total_slots}; x86-64 DR0..DR3 hardware limit)"
        )
        .into());
    }

    let mut run = run_perf_watch(&mut session, &specs, dependent, &cfg, mem_reader)?;
    run.observation.duration_requested_ms = args.duration_ms;
    run.observation.elapsed_ms = run.observation.elapsed_ms.saturating_add(arm_wait_ms);
    let mut report = build_watch_report_with_dependent(
        session.process,
        run.observation,
        run.watches,
        run.dependent,
        args.regs,
        mem_file.is_some(),
    );
    report.arm = arm_result;
    emit_watch_report(&report, args, out)
}

#[cfg(any(target_os = "linux", test))]
fn emit_watch_report(report: &WatchReport, args: &WatchCliArgs<'_>, out: &mut dyn Write) -> Result<(), Box<dyn Error>> {
    if args.keep.stream {
        // Every kept sample was a stdout line already; the last stdout line is the full report.
        let line = serde_json::to_string(&serde_json::json!({ "report": report }))?;
        if !crate::live::probe::output::emit_hit_line(&line) {
            return Err("stdout closed before the --json-lines report".into());
        }
    } else if args.json {
        serde_json::to_writer(&mut *out, report)?;
        writeln!(out)?;
    } else {
        write_watch_table(report, out)?;
    }
    Ok(())
}

#[cfg(any(target_os = "linux", test))]
#[must_use]
pub fn build_watch_report_with_dependent(
    process: ProcessMeta,
    observation: ProbeObservation,
    watches: Vec<WatchTargetResult>,
    dependent_watches: Vec<DependentWatchResult>,
    want_regs: bool,
    mem_snapshot_available: bool,
) -> WatchReport {
    WatchReport {
        schema_version: SCHEMA_VERSION,
        tool: TOOL_NAME,
        tool_version: TOOL_VERSION,
        operation: "live_watch",
        backend: "perf_breakpoint",
        capabilities: build_watch_capabilities(want_regs, mem_snapshot_available),
        process,
        observation,
        watches,
        dependent_watches,
        arm: None,
    }
}

#[cfg(any(target_os = "linux", test))]
pub fn write_watch_table(report: &WatchReport, out: &mut dyn Write) -> std::io::Result<()> {
    write_watch_header(&report.process, out)?;
    if let Some(arm) = &report.arm {
        let va = arm.static_va.0;
        match arm.armed_after_ms {
            Some(ms) => writeln!(out, "arm {va:#x}  armed after {ms}ms")?,
            None => writeln!(out, "arm {va:#x}  not armed: the address did not run; no watchpoint was attached")?,
        }
    }
    let loss_str = match &report.observation.lost_events {
        LostEvents::Known { total, .. } => format!("{total}"),
        LostEvents::Unknown { .. } => "unknown".to_owned(),
    };
    let bound_note = if report.observation.counts_are_lower_bound { " (lower_bound)" } else { "" };
    writeln!(
        out,
        "backend {}  pid_isolated_wp {}  elapsed {}ms/{}ms  stop {}  seeded_tids {}  dyn_tids {}  excluded_tgid {}  lost {loss_str}{bound_note}",
        report.backend,
        report.capabilities.pid_isolated_watchpoint.collected,
        report.observation.elapsed_ms,
        report.observation.duration_requested_ms,
        report.observation.stop_reason.as_str(),
        report.observation.thread_coverage.seeded_tids,
        report.observation.thread_coverage.dynamically_attached_tids,
        report.observation.thread_coverage.excluded_other_tgid_events,
    )?;
    for w in &report.watches {
        let static_str = w.static_va.map_or_else(|| "-".to_owned(), |v| format!("{:#x}", v.0));
        let init_str = w.initial_snapshot.map_or_else(|| "-".to_owned(), |v| format!("{:#x}", v.0));
        let latest_str = w.latest_snapshot.map_or_else(|| "-".to_owned(), |v| format!("{:#x}", v.0));
        let filtered = if w.samples_value_filtered > 0 {
            format!("  value_filtered {}", w.samples_value_filtered)
        } else {
            String::new()
        };
        writeln!(
            out,
            "watch runtime {:#x}  static {static_str}  len {}B  access {}  region {} ({})  init {init_str}  latest {latest_str}  hits {}{filtered}",
            w.runtime_va.0, w.len_bytes, w.access, w.region, w.perms, w.accepted_hits,
        )?;
        write_writer_and_samples(&w.writer_sites, &w.samples, out)?;
    }
    for d in &report.dependent_watches {
        let leaf_str = d.active_leaf_runtime_va.map_or_else(|| "-".to_owned(), |v| format!("{:#x}", v.0));
        let filtered = if d.samples_value_filtered > 0 {
            format!("  value_filtered {}", d.samples_value_filtered)
        } else {
            String::new()
        };
        writeln!(
            out,
            "follow ptr_slot {:#x}+{}  state {}  gen {}  leaf {leaf_str}  slots {}  root_hits {}  leaf_hits {}{filtered}",
            d.ptr_slot_runtime_va.0,
            d.leaf_offset,
            d.binding_state.as_str(),
            d.generation,
            d.hardware_slots_reserved,
            d.root_ptr_slot_hits,
            d.accepted_hits,
        )?;
        write_writer_and_samples(&d.writer_sites, &d.samples, out)?;
    }
    Ok(())
}

#[cfg(any(target_os = "linux", test))]
fn write_writer_and_samples(
    sites: &[WriterSiteEntry],
    samples: &[crate::live::watch::types::WatchHitSample],
    out: &mut dyn Write,
) -> std::io::Result<()> {
    for site in sites {
        let trap_s = site.trap_static_ip.map_or_else(|| "-".to_owned(), |v| format!("{:#x}", v.0));
        let writer_s = site.candidate_writer_static_ip.map_or_else(|| "-".to_owned(), |v| format!("{:#x}", v.0));
        let fn_s = site.writer_function.map_or_else(|| "-".to_owned(), |v| format!("{:#x}", v.0));
        let (sym, text, conf) = (
            site.writer_symbol.as_deref().unwrap_or("-"),
            site.candidate_writer_text.as_deref().unwrap_or("-"),
            site.confidence.as_str(),
        );
        let values = match (site.written_min, site.written_max) {
            (Some(lo), Some(hi)) => format!("  values {:#x}..={:#x}", lo.0, hi.0),
            _ => String::new(),
        };
        writeln!(
            out,
            "  writer {writer_s} (trap {:#x} / static {trap_s})  fn {fn_s} ({sym})  insn \"{text}\"  conf {conf}  hits {}{values}  [{}]",
            site.trap_runtime_ip.0, site.hits, site.caveat
        )?;
    }
    for sample in samples {
        let val_desc = match &sample.written_value {
            WrittenValueRecovery::CandidateRegisterStore { register, width_bytes, value, .. } => {
                format!("candidate_reg:{register}({width_bytes}B)={:#x}", value.0)
            }
            WrittenValueRecovery::CandidateImmediateStore { width_bytes, value, .. } => {
                format!("candidate_imm({width_bytes}B)={:#x}", value.0)
            }
            WrittenValueRecovery::Unknown { reason } => format!("unknown({reason})"),
        };
        let writer_s = sample.candidate_writer_static_ip.map_or_else(|| "-".to_owned(), |v| format!("{:#x}", v.0));
        writeln!(
            out,
            "  sample tid {}  writer {writer_s}  trap {:#x}  value {val_desc}",
            sample.tid, sample.trap_runtime_ip.0,
        )?;
    }
    Ok(())
}

#[cfg(any(target_os = "linux", test))]
fn write_watch_header(proc_meta: &ProcessMeta, out: &mut dyn Write) -> std::io::Result<()> {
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
#[must_use]
pub fn finalize_watch_observation(
    ctx: &WatchDrainCtx<'_>,
    cfg: &WatchRunConfig<'_>,
    seeded_tids: usize,
    elapsed_ms: u64,
    stop_reason: ProbeStopReason,
) -> ProbeObservation {
    let lost_events = if ctx.decode_errors > 0 {
        LostEvents::Unknown { reason: format!("{} malformed perf watch ring record(s)", ctx.decode_errors) }
    } else {
        LostEvents::Known {
            overrun: 0,
            commit_overrun: 0,
            dropped_events: 0,
            perf_lost_records: ctx.perf_lost_records,
            total: ctx.perf_lost_records,
        }
    };
    let truncated_by_max_events =
        stop_reason == ProbeStopReason::MaxEvents || ctx.hit_max_events || ctx.total_accepted >= cfg.max_events;
    let effective_stop = if truncated_by_max_events && stop_reason == ProbeStopReason::DurationElapsed {
        ProbeStopReason::MaxEvents
    } else {
        stop_reason
    };
    let dynamically_attached_tids = ctx.dynamically_attached_tids;
    let pending_unattached =
        u64::try_from(ctx.pending_new_tids.iter().filter(|tid| !ctx.attached_tids.contains(tid)).count()).unwrap_or(0);
    let unattached_fork_tids = ctx.unattached_fork_tids.saturating_add(pending_unattached);

    let mut reasons = ctx.coverage_gap_reasons.clone();
    if dynamically_attached_tids > 0 && !reasons.iter().any(|r| r == "dynamic_tid_inherit_false_pre_attach_window") {
        reasons.push("dynamic_tid_inherit_false_pre_attach_window".to_owned());
    }
    if unattached_fork_tids > 0 && !reasons.iter().any(|r| r.contains("dynamic_tid") || r.contains("unattached")) {
        reasons.push("unattached_fork_tids".to_owned());
    }
    if ctx.decode_errors > 0 {
        reasons.push("malformed_perf_ring_records".to_owned());
    }
    let has_dependent = !ctx.dependent.is_empty();
    let partial_coverage = unattached_fork_tids > 0
        || dynamically_attached_tids > 0
        || ctx.ambiguous_tid > 0
        || ctx.decode_errors > 0
        || has_dependent;
    let counts_are_lower_bound = lost_events.has_possible_loss() || truncated_by_max_events || partial_coverage;

    ProbeObservation {
        duration_requested_ms: u64::try_from(cfg.duration.as_millis()).unwrap_or(u64::MAX),
        elapsed_ms,
        max_events: cfg.max_events,
        stop_reason: effective_stop,
        truncated_by_max_events,
        thread_coverage: ThreadCoverage {
            seeded_tids,
            dynamically_attached_tids,
            unattached_fork_tids,
            event_fork_enabled: true,
            record_tgid_enabled: true,
            excluded_other_tgid_events: ctx.excluded_other_tgid,
            ambiguous_tid_events: ctx.ambiguous_tid,
            unparsed_events: ctx.decode_errors,
            partial_coverage,
            partial_coverage_reasons: reasons,
            note: "per_tid_perf_breakpoint_dr0_dr3_mmap_ring_plus_fork_record_and_proc_task_attach",
        },
        thread_changes: Vec::new(),
        thread_changes_truncated: false,
        every: 1,
        first: None,
        until_hits: None,
        lost_events,
        counts_are_lower_bound,
    }
}

#[cfg(any(target_os = "linux", test))]
#[must_use]
pub fn build_watch_results(
    specs: &[WatchTargetSpec],
    accumulators: Vec<WatchAccumulator>,
    mem_reader: Option<&dyn ReadAt>,
) -> Vec<WatchTargetResult> {
    specs
        .iter()
        .zip(accumulators)
        .map(|(spec, acc)| {
            let latest_snapshot = mem_reader.and_then(|r| read_watch_scalar(r, spec.runtime_va, spec.len_bytes));
            let snapshot_changed = spec.initial_snapshot.zip(latest_snapshot).map(|(b, a)| b != a);
            let mut writer_sites: Vec<WriterSiteEntry> = acc.writer_sites.into_values().collect();
            writer_sites.sort_by(|a, b| b.hits.cmp(&a.hits).then_with(|| a.trap_runtime_ip.cmp(&b.trap_runtime_ip)));
            WatchTargetResult {
                input: HexAddr(spec.input),
                runtime_va: HexAddr(spec.runtime_va),
                static_va: spec.static_va.map(HexAddr),
                region: spec.region.clone(),
                perms: spec.perms.clone(),
                access: spec.access.as_str(),
                len_bytes: spec.len_bytes.as_u8(),
                initial_snapshot: spec.initial_snapshot,
                latest_snapshot,
                snapshot_changed,
                snapshot_caveat: WATCH_SNAPSHOT_CAVEAT,
                accepted_hits: acc.accepted_hits,
                first_timestamp_ns: acc.first_timestamp_ns,
                last_timestamp_ns: acc.last_timestamp_ns,
                writer_sites,
                samples_truncated: acc.samples_truncated,
                samples_value_filtered: acc.samples_value_filtered,
                samples: acc.samples,
            }
        })
        .collect()
}
