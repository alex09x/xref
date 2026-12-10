/*
 * XRef — sampling profile capture and analysis
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */
pub mod aggregate;
pub mod alloc;
pub mod analyze;
pub mod annotate;
pub mod annotate_c;
pub mod blocks;
pub mod callsite;
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
pub mod capture;
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod capture_stream;
pub mod cli;
pub mod codec;
mod codec_sample;
pub mod config;
pub mod diff;
pub mod events;
#[cfg(any(test, all(target_os = "linux", target_arch = "x86_64")))]
pub mod flight;
pub mod focus;
#[cfg(target_os = "linux")]
mod follow;
pub mod heap;
mod hints;
pub mod import_cut;
mod import_maps;
mod import_native;
mod import_native_compressed;
mod import_native_header;
mod import_native_identity;
mod import_native_mmaps;
mod import_native_pt;
mod import_native_read;
mod import_native_records;
mod import_native_regs;
pub mod import_text;
pub mod lines;
#[cfg(any(target_os = "linux", test))]
pub mod live_cli;
#[cfg(target_os = "macos")]
pub mod macos;
mod matched_windows;
#[cfg(any(target_os = "linux", test))]
pub mod mcp;
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod module_hash;
pub mod names;
#[cfg(test)]
mod nested_aux_expand;
#[cfg(test)]
mod nested_aux_normalize;
mod nested_aux_relocate;
mod nested_aux_stream;
pub mod offline_cli;
mod parallel;
#[cfg(any(test, all(target_os = "linux", target_arch = "x86_64")))]
pub mod perf_decode;
mod pt_aux_identity;
#[cfg(test)]
mod pt_aux_session;
mod pt_decode;
mod pt_mapping;
mod pt_packet;
mod pt_synthesis;
#[cfg(test)]
mod pt_time;
mod recording_warnings;
pub mod report;
pub mod resolve;
pub mod sample_text;
pub mod sched;
pub mod stat;
#[cfg(all(test, target_os = "linux", target_arch = "x86_64"))]
mod tests_diff_replaced;
#[cfg(test)]
mod tests_event_rows;
#[cfg(test)]
mod tests_event_sort;
#[cfg(test)]
mod tests_events;
#[cfg(test)]
mod tests_import_cut;
#[cfg(all(test, target_os = "macos"))]
mod tests_macos;
#[cfg(test)]
mod tests_merged_windows;
#[cfg(test)]
mod tests_native_records;
#[cfg(all(test, target_os = "linux", target_arch = "x86_64"))]
mod tests_pt_import;
#[cfg(test)]
mod tests_pt_mixed;
#[cfg(test)]
mod tests_report_window;
#[cfg(test)]
mod tests_sampler_report;
#[cfg(test)]
mod tests_time_windows;
pub mod time_range;
pub mod timeline;
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod trigger;
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod trigger_tracefs;
pub mod types;
pub mod unwind;
mod windowing;
mod windows_cli;
pub mod windows_file;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_import_text;
#[cfg(all(test, target_os = "linux", target_arch = "x86_64"))]
mod tests_lbr_compiled;
#[cfg(all(test, target_os = "linux", target_arch = "x86_64"))]
mod tests_live;
#[cfg(all(test, target_os = "linux", target_arch = "x86_64"))]
mod tests_live_alloc;
#[cfg(all(test, target_os = "linux", target_arch = "x86_64"))]
mod tests_live_aux;
#[cfg(all(test, target_os = "linux", target_arch = "x86_64"))]
mod tests_live_compressed;
#[cfg(all(test, target_os = "linux", target_arch = "x86_64"))]
mod tests_live_follow;
#[cfg(all(test, target_os = "linux", target_arch = "x86_64"))]
mod tests_live_perf;
#[cfg(all(test, target_os = "linux", target_arch = "x86_64"))]
mod tests_live_read;
#[cfg(all(test, target_os = "linux", target_arch = "x86_64"))]
mod tests_live_scenarios;
#[cfg(all(test, target_os = "linux", target_arch = "x86_64"))]
mod tests_live_sched;
#[cfg(test)]
mod tests_misc;
#[cfg(all(test, target_os = "linux", target_arch = "x86_64"))]
mod tests_multi;
#[cfg(test)]
mod tests_perf;
#[cfg(all(test, target_os = "linux", target_arch = "x86_64"))]
mod tests_rust;
