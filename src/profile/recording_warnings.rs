/*
 * XRef — what a recording's header and footer warn about
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */
use super::resolve::MappingIndex;
use super::types::{Footer, Header};
use std::collections::BTreeSet;

/// The warnings every report of a recording carries, from how it was captured or imported, and
/// whether they make the report partial. `target_cfi` says whether the target's CFI was found.
pub(super) fn recording_warnings(
    header: &Header,
    footer: &Footer,
    maps_truncated: bool,
    index: &MappingIndex,
    target_cfi: bool,
) -> (BTreeSet<String>, bool) {
    let mut warnings = BTreeSet::new();
    let mut incomplete = false;
    let mut warn = |name: &str, partial: bool| {
        warnings.insert(name.to_owned());
        incomplete |= partial;
    };
    if header.event == super::types::SYNTHETIC_PT_EVENT {
        warn("intel_pt_instruction_events_are_not_cpu_samples", true);
        warn("intel_pt_instruction_timing_unavailable", true);
    }
    if maps_truncated {
        warn("mapping_budget_exhausted", true);
    }
    if footer.partial_coverage || footer.dropped > 0 {
        warn("capture_coverage_is_incomplete", true);
    }
    if footer.stop_reason.starts_with("import_aux_trace_not_decoded") {
        warn("aux_trace_not_decoded", false);
    }
    if header.trigger_static_va.is_some() {
        // The system-wide trigger sees every thread, but CPU samplers attach per thread after it is
        // seen: a thread that exits within the attach latency contributes no samples to the window.
        warn("trigger_window_samples_miss_threads_that_exit_before_attach", false);
        if header.schema_version < 4 {
            // Written before the system-wide trigger (schema 4): it may have used per-thread
            // triggers, which miss a thread that starts, hits and exits between /proc polls.
            warn("trigger_misses_threads_shorter_than_the_proc_poll_interval", false);
        }
    }
    if header.binary_match == "perf_data_mmap_unverified" {
        warn("perf_mmap_target_identity_or_runtime_bytes_unverified", true);
    }
    if footer.stop_reason == "intel_pt_instruction_budget_exhausted" {
        warn("intel_pt_instruction_budget_exhausted", false);
    }
    if matches!(header.binary_match.as_str(), "caller_supplied_base_unverified" | "caller_supplied_maps_unverified") {
        warn("import_target_mapping_is_synthetic_and_base_is_unverified", true);
        if header.event.starts_with("perf_script") {
            warn("perf_script_may_not_include_lost_events_or_mapping_changes", true);
            warn("perf_script_periods_and_timestamps_may_be_missing", true);
        } else if header.event.starts_with("perf_data:") {
            warn("perf_data_may_have_missing_identity_mapping_or_sample_metadata", true);
        }
    }
    if header.trigger_static_va.is_some() {
        warn("loss_counts_cover_the_entire_capture_not_only_the_trigger_window", false);
        if header.schema_version >= 3 {
            warn("trigger_sampling_starts_after_observer_receives_event", false);
        }
        if footer.trigger_lost > 0 {
            warn("trigger_events_lost", true);
        }
    }
    if header.callchain == "dwarf" && !target_cfi {
        warn("target_cfi_unavailable", false);
    }
    if header.kept_spans.is_some() {
        // `profile import --time-from/--windows`: the time between the spans is not in the file.
        warn("import_kept_only_the_samples_within_time_spans", false);
    }
    if header.callchain == "lbr" {
        warn("lbr_is_a_bounded_branch_history_not_a_proven_complete_stack", false);
    }
    if index.modules.iter().any(|module| module.kind == "shared_object" && module.symbols_loaded) {
        warn("module_file_snapshot_not_proof_of_live_memory_bytes", false);
    }
    (warnings, incomplete)
}
