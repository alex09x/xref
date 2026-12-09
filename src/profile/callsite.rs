/*
 * XRef — `profile report --by callsite --of FN`: the calls that entered a hot function
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! The samples in the `--of` functions (a hot `memcpy`, `memcmp` or allocator entry), grouped by
//! the instruction that called them: the caller's frame holds the return address, and the call is
//! the instruction before it. Each row gives the inline chain at the call (from DWARF) and the
//! arguments it is made with that hold a constant, such as a copy length.

use serde::Serialize;
use std::io::Write;

use super::aggregate::{Callsite, FunctionKey};
use super::analyze::Analysis;
use super::report::{label, percent};
use crate::image::Image;
use crate::inline_frames::InlineFrame;

#[derive(Debug, Serialize)]
pub struct Arg {
    pub slot: String,
    pub value: u64,
}

#[derive(Debug, Serialize)]
pub struct Row {
    pub function: String,
    pub caller: Option<String>,
    /// The call instruction, in the caller's static addresses.
    pub call: Option<String>,
    pub samples: u64,
    pub percent_of_function: f64,
    pub percent: f64,
    /// The source frames at the call, innermost first.
    pub inline: Vec<InlineFrame>,
    /// Arguments holding a constant when the call is made.
    pub args: Vec<Arg>,
    /// The site's share of each further event's samples in the functions, when several were sampled.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub events: Vec<super::events::Cell>,
    /// With several events: each event's counts of the site, the leading one first. The sampled
    /// function is the innermost frame, so self and total are the same.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub event_counts: Vec<super::events::EventCounts>,
    /// Their ratios (instructions per cycle, misses per 1000 cycles).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ratios: Option<super::events::RowRatios>,
    /// Why the call is not shown: `no_caller_frame`, `caller_in_a_library`, `not_a_call`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<&'static str>,
}

#[derive(Debug, Serialize)]
pub struct CallsiteReport {
    pub of: Vec<String>,
    /// The sampled functions the patterns matched.
    pub functions: Vec<String>,
    /// Samples in them: the sum of every row, shown or not.
    pub samples: u64,
    pub profile_samples: u64,
    pub percent: f64,
    pub sites: usize,
    pub rows: Vec<Row>,
    pub warnings: Vec<String>,
}

/// Whether `name` matches `pattern`, where `*` stands for any text and `?` for one character.
pub fn glob(pattern: &str, name: &str) -> bool {
    let (pattern, name): (Vec<char>, Vec<char>) = (pattern.chars().collect(), name.chars().collect());
    let (mut p, mut n, mut star, mut mark) = (0, 0, None, 0);
    while n < name.len() {
        if p < pattern.len() && (pattern[p] == '?' || pattern[p] == name[n]) {
            p += 1;
            n += 1;
        } else if p < pattern.len() && pattern[p] == '*' {
            star = Some(p);
            mark = n;
            p += 1;
        } else if let Some(at) = star {
            p = at + 1;
            mark += 1;
            n = mark;
        } else {
            return false;
        }
    }
    pattern[p..].iter().all(|&c| c == '*')
}

/// A function's name without its module (`libc.so.6:memcpy` is `memcpy`).
fn bare(label: &str) -> &str {
    label.split_once(':').map_or(label, |(_, name)| name)
}

/// The instruction of `function` (in the target) holding `address`, when it is a call.
fn call_at(image: &Image, address: u64) -> Result<(u64, std::ops::Range<u64>), &'static str> {
    let function = image.function_at(address).ok_or("not_a_call")?;
    let code = image.code(&function).ok_or("not_a_call")?;
    let mut found = None;
    crate::scan::decode(code, function.start, |instruction| {
        if (instruction.ip()..instruction.next_ip()).contains(&address) {
            found = Some((
                instruction.ip(),
                matches!(instruction.flow_control(), iced_x86::FlowControl::Call | iced_x86::FlowControl::IndirectCall),
            ));
        }
    });
    match found {
        Some((ip, true)) => Ok((ip, function)),
        _ => Err("not_a_call"),
    }
}

#[allow(clippy::too_many_lines)] // One pass selects the sites, ranks them and describes each.
pub fn build(analysis: &Analysis, image: &Image, of: &[String], top: usize) -> Result<CallsiteReport, String> {
    let named = |key: FunctionKey| label(image, &analysis.modules, key);
    let mut leaves: std::collections::BTreeMap<FunctionKey, String> = std::collections::BTreeMap::new();
    let mut matches = |key: FunctionKey| {
        let leaf = leaves.entry(key).or_insert_with(|| named(key));
        of.iter().any(|pattern| glob(pattern, bare(leaf)) || glob(pattern, leaf))
    };
    let mut sites: Vec<(&Callsite, u64)> = Vec::new();
    for (site, &samples) in &analysis.aggregate.callsites {
        if matches(site.leaf) {
            sites.push((site, samples));
        }
    }
    // The further events' samples in the same functions, for their columns.
    let others: Vec<(&str, &super::aggregate::Aggregate, u64)> = analysis
        .events
        .iter()
        .map(|event| {
            let total = event
                .aggregate
                .callsites
                .iter()
                .filter(|(site, _)| matches(site.leaf))
                .map(|(_, samples)| samples)
                .sum();
            (event.name.as_str(), &event.aggregate, total)
        })
        .collect();
    if sites.is_empty() {
        return Err(format!("no sampled function is named {}", of.join(" or ")));
    }
    let total: u64 = sites.iter().map(|(_, samples)| samples).sum();
    sites.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
    let mut functions: Vec<String> = sites.iter().map(|(site, _)| leaves[&site.leaf].clone()).collect();
    functions.sort();
    functions.dedup();
    let count = sites.len();
    sites.truncate(top);
    let calls: Vec<Result<(u64, std::ops::Range<u64>), &'static str>> = sites
        .iter()
        .map(|(site, _)| match (site.caller, site.instruction) {
            (None, _) => Err("no_caller_frame"),
            (Some(caller), Some(address)) if caller.module == 1 => call_at(image, address),
            _ => Err("caller_in_a_library"),
        })
        .collect();
    let addresses: Vec<u64> = calls.iter().filter_map(|call| call.as_ref().ok().map(|(ip, _)| *ip)).collect();
    let mut chains = crate::inline_frames::frames_at(image, &addresses)?.into_iter();
    let profile_samples = analysis.aggregate.samples;
    let rows = sites
        .iter()
        .zip(calls)
        .map(|((site, samples), call)| {
            let (call, inline, args, note) = match call {
                Ok((ip, function)) => {
                    let args = crate::callargs::scan::at(image, &function, ip)
                        .map(|call| {
                            call.args
                                .iter()
                                .map(|(slot, value)| Arg { slot: slot.to_string(), value: *value })
                                .collect()
                        })
                        .unwrap_or_default();
                    (Some(format!("{ip:#x}")), chains.next().unwrap_or_default(), args, None)
                }
                Err(note) => (None, Vec::new(), Vec::new(), Some(note)),
            };
            let events = others
                .iter()
                .map(|(name, aggregate, total)| {
                    let samples = aggregate.callsites.get(site).copied().unwrap_or(0);
                    super::events::Cell {
                        event: (*name).to_owned(),
                        samples,
                        percent: percent(samples, *total),
                        period: aggregate.callsite_periods.get(site).copied().unwrap_or(0),
                    }
                })
                .collect();
            let (event_counts, ratios) = if others.is_empty() {
                (Vec::new(), None)
            } else {
                let site_counts = |aggregate: &super::aggregate::Aggregate| {
                    let samples = aggregate.callsites.get(site).copied().unwrap_or(0);
                    let period = aggregate.callsite_periods.get(site).copied().unwrap_or(0);
                    super::aggregate::Counts {
                        self_samples: samples,
                        total_samples: samples,
                        self_period: period,
                        total_period: period,
                    }
                };
                let (counts, ratios) = super::events::row_counts(
                    super::events::aggregates(analysis)
                        .into_iter()
                        .map(|(name, aggregate)| (name, site_counts(aggregate), aggregate.samples)),
                );
                (counts, Some(ratios))
            };
            Row {
                function: leaves[&site.leaf].clone(),
                events,
                event_counts,
                ratios,
                caller: site.caller.map(named),
                call,
                samples: *samples,
                percent_of_function: percent(*samples, total),
                percent: percent(*samples, profile_samples),
                inline,
                args,
                note,
            }
        })
        .collect();
    let mut warnings = Vec::new();
    match analysis.header.callchain.as_str() {
        "fp" | "imported_perf_script" => warnings.push(
            "frame_pointer_chains_skip_the_caller_of_a_leaf_without_a_frame: record with --callers dwarf".to_owned(),
        ),
        "none" => warnings.push("recorded_without_call_chains: every sample lacks its caller".to_owned()),
        _ => {}
    }
    Ok(CallsiteReport {
        of: of.to_vec(),
        functions,
        samples: total,
        profile_samples,
        percent: percent(total, profile_samples),
        sites: count,
        rows,
        warnings,
    })
}

/// `rdx=144`; large values in hex.
fn argument(arg: &Arg) -> String {
    if arg.value < 0x10000 { format!("{}={}", arg.slot, arg.value) } else { format!("{}={:#x}", arg.slot, arg.value) }
}

pub fn write(
    analysis: &Analysis,
    image: &Image,
    of: &[String],
    top: usize,
    json: bool,
    out: &mut dyn Write,
) -> Result<(), Box<dyn std::error::Error>> {
    let report = build(analysis, image, of, top)?;
    if json {
        serde_json::to_writer_pretty(&mut *out, &report)?;
        writeln!(out)?;
        return Ok(());
    }
    writeln!(
        out,
        "callsites of {}: {} samples, {:.2}% of {}, from {} call sites",
        report.functions.join(", "),
        report.samples,
        report.percent,
        report.profile_samples,
        report.sites
    )?;
    if let Some(window) = &analysis.time_window {
        window.write(out)?;
    }
    let several = report.functions.len() > 1;
    for row in &report.rows {
        let caller = row.caller.as_deref().unwrap_or("(no caller frame)");
        let site = row.call.as_deref().map_or_else(|| caller.to_owned(), |call| format!("{call} in {caller}"));
        let args = if row.args.is_empty() {
            String::new()
        } else {
            format!(" ({})", row.args.iter().map(argument).collect::<Vec<_>>().join(", "))
        };
        let into = if several { format!(" -> {}", row.function) } else { String::new() };
        let note = row.note.map_or_else(String::new, |note| format!(" [{}]", note.replace('_', " ")));
        let events = row.events.iter().fold(String::new(), |mut text, cell| {
            let _ = std::fmt::Write::write_fmt(&mut text, format_args!("  {} {:.2}%", cell.event, cell.percent));
            text
        });
        writeln!(out, "{:>7.2}% {:>10} {site}{args}{into}{note}{events}", row.percent_of_function, row.samples)?;
        for frame in &row.inline {
            writeln!(out, "{:>19}{frame}", "")?;
        }
    }
    if report.sites > report.rows.len() {
        writeln!(out, "{} more call sites", report.sites - report.rows.len())?;
    }
    for warning in &report.warnings {
        writeln!(out, "warning: {warning}")?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::glob;

    #[test]
    fn a_glob_matches_whole_names() {
        assert!(glob("memcpy", "memcpy"));
        assert!(!glob("memcpy", "memcpy_chk"));
        assert!(glob("mem*", "memmove"));
        assert!(glob("*memmove*", "__memmove_avx_unaligned_erms"));
        assert!(glob("mem?py", "memcpy"));
        assert!(!glob("mem*", "__memcpy"));
        assert!(glob("*", ""));
        assert!(glob("a*b*c", "aXbYbZc"));
        assert!(!glob("a*b*c", "aXbYbZ"));
    }

    /// The two memcpy calls of `pump` in tests/fixtures/callsite.c: each inside its own inlined
    /// helper, each with its length in rdx.
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    #[test]
    fn each_call_site_has_its_inline_chain_and_its_constant_length() {
        let dir = std::env::temp_dir().join(format!("xref-callsite-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/callsite.c");
        let program = dir.join("callsite");
        let built = std::process::Command::new("cc")
            .args(["-O2", "-g", "-U_FORTIFY_SOURCE", "-fno-builtin", "-o"])
            .arg(&program)
            .arg(source)
            .status();
        if !built.is_ok_and(|status| status.success()) {
            eprintln!("skipped: no C compiler");
            return;
        }
        let image = crate::image::Image::load(&program).unwrap();
        let pump = crate::graph::resolve(&image, "pump").unwrap();
        let mut calls = Vec::new();
        crate::scan::decode(image.code(&pump).unwrap(), pump.start, |instruction| {
            if instruction.flow_control() == iced_x86::FlowControl::Call {
                calls.push(instruction.ip());
            }
        });
        let mut found = Vec::new();
        for ip in calls {
            // The caller frame's instruction is one byte before the return address.
            let (call, function) = super::call_at(&image, ip + 2).unwrap();
            assert_eq!((call, function.start), (ip, pump.start));
            let chain = crate::inline_frames::frames_at(&image, &[call]).unwrap().remove(0);
            let names: Vec<_> = chain.iter().map(|frame| frame.function.clone().unwrap_or_default()).collect();
            let length = crate::callargs::scan::at(&image, &function, call)
                .and_then(|call| call.args.iter().find(|(slot, _)| slot.to_string() == "rdx").map(|(_, value)| *value));
            found.push((names, length, chain.first().and_then(|frame| frame.line)));
        }
        found.sort();
        assert_eq!(found.len(), 2, "{found:?}");
        assert_eq!(found[0].0, ["copy_header", "pump"], "{found:?}");
        assert_eq!(found[0].1, Some(144), "{found:?}");
        assert_eq!(found[1].0, ["copy_record", "pump"], "{found:?}");
        assert_eq!(found[1].1, Some(256), "{found:?}");
        assert!(found.iter().all(|(_, _, line)| line.is_some()), "{found:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
