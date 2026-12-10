/*
 * XRef — profile report rendering
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */
use super::{
    aggregate::{Counts, FunctionKey},
    analyze::Analysis,
    blocks::BlockRow,
    resolve::Module,
    types::{Footer, Header},
};
use serde::Serialize;
use std::io::{self, Write};

#[derive(Debug, Serialize)]
pub struct FunctionRow {
    pub function: FunctionKey,
    pub label: String,
    pub counts: Counts,
    pub self_percent: f64,
    pub total_percent: f64,
    /// With several events: each event's counts of the function, the leading one first.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub events: Vec<super::events::EventCounts>,
    /// Their ratios (instructions per cycle, misses per 1000 cycles), of self and of total counts.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ratios: Option<super::events::RowRatios>,
}

#[derive(Debug, Serialize)]
pub struct InstructionRow {
    pub function: FunctionKey,
    pub address: u64,
    pub samples: u64,
    pub percent: f64,
}

#[derive(Debug, Serialize)]
pub struct PathRow {
    pub frames: Vec<FunctionKey>,
    pub samples: u64,
    pub percent: f64,
    /// With several events: each event's samples and counted periods of the chain.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub events: Vec<super::events::Cell>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ratios: Option<super::events::Ratios>,
}

#[derive(Debug, Serialize)]
pub struct ThreadFunction {
    pub label: String,
    pub samples: u64,
    /// Of the thread's samples.
    pub percent: f64,
}

#[derive(Debug, Serialize)]
pub struct ThreadRow {
    pub tid: u32,
    pub samples: u64,
    pub percent: f64,
    /// The functions the thread's samples were in (self), most first.
    pub functions: Vec<ThreadFunction>,
}

#[derive(Debug, Serialize)]
pub struct Report {
    pub schema_version: u32,
    pub header: Header,
    pub footer: Footer,
    pub samples: u64,
    /// Samples `--exclude` left out.
    pub excluded_samples: u64,
    /// The samples the shares are of.
    pub share_base: u64,
    pub total_period: u64,
    pub ignored_samples: u64,
    pub unresolved_frames: u64,
    pub incomplete: bool,
    pub modules: Vec<Module>,
    pub functions: Vec<FunctionRow>,
    pub instructions: Vec<InstructionRow>,
    pub blocks: Vec<BlockRow>,
    pub paths: Vec<PathRow>,
    /// Threads by samples.
    pub threads: Vec<ThreadRow>,
    pub warnings: Vec<String>,
    /// Sentences on what the samples can mislead about, with what to do.
    pub notes: Vec<String>,
    /// The span of the recording kept by a time selection.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub time_window: Option<super::time_range::TimeWindow>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pt: Option<PtReport>,
    /// The columns of the further events of a capture that sampled several.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub events: Option<super::events::EventsReport>,
}

#[derive(Debug, Serialize)]
pub struct PtReport {
    pub instruction_events: u64,
    pub ignored_events: u64,
    pub unresolved_frames: u64,
    pub incomplete: bool,
    pub functions: Vec<FunctionRow>,
    pub instructions: Vec<InstructionRow>,
    pub blocks: Vec<BlockRow>,
    pub paths: Vec<PathRow>,
}

fn pt_report(analysis: &Analysis, image: &crate::image::Image, top: usize) -> Option<PtReport> {
    let aggregate = analysis.pt_aggregate.as_ref()?;
    let total = aggregate.samples;
    let mut functions: Vec<_> = aggregate
        .functions
        .iter()
        .map(|(function, counts)| FunctionRow {
            function: *function,
            label: label(image, &analysis.modules, *function),
            counts: *counts,
            self_percent: percent(counts.self_samples, total),
            total_percent: percent(counts.total_samples, total),
            events: Vec::new(),
            ratios: None,
        })
        .collect();
    functions.sort_by(|a, b| {
        b.counts
            .self_samples
            .cmp(&a.counts.self_samples)
            .then_with(|| b.counts.total_samples.cmp(&a.counts.total_samples))
            .then_with(|| a.function.cmp(&b.function))
    });
    let mut instructions: Vec<_> = aggregate
        .instructions
        .iter()
        .map(|((function, address), count)| InstructionRow {
            function: *function,
            address: *address,
            samples: *count,
            percent: percent(*count, total),
        })
        .collect();
    instructions
        .sort_by(|a, b| b.samples.cmp(&a.samples).then_with(|| (a.function, a.address).cmp(&(b.function, b.address))));
    let mut blocks = super::blocks::collect(image, aggregate);
    let mut paths: Vec<_> = aggregate
        .paths
        .iter()
        .map(|(frames, count)| PathRow {
            frames: frames.clone(),
            samples: *count,
            percent: percent(*count, total),
            events: Vec::new(),
            ratios: None,
        })
        .collect();
    paths.sort_by(|a, b| b.samples.cmp(&a.samples).then_with(|| a.frames.cmp(&b.frames)));
    functions.truncate(top);
    instructions.truncate(top);
    blocks.truncate(top);
    paths.truncate(top);
    Some(PtReport {
        instruction_events: total,
        ignored_events: analysis.pt_ignored,
        unresolved_frames: analysis.pt_unresolved,
        incomplete: aggregate.incomplete,
        functions,
        instructions,
        blocks,
        paths,
    })
}

#[allow(clippy::cast_precision_loss)] // Percentages are display estimates, counts remain exact u64 values.
pub(super) fn percent(count: u64, total: u64) -> f64 {
    if total == 0 { 0.0 } else { (count as f64) * 100.0 / (total as f64) }
}

pub(super) fn label(image: &crate::image::Image, modules: &[Module], function: FunctionKey) -> String {
    let module = modules.iter().find(|module| module.id == function.module);
    let name = if function.module == 1 {
        "target"
    } else {
        module.map_or("unknown", |module| if module.path.is_empty() { module.kind } else { module.path.as_str() })
    };
    function.start.map_or_else(
        || format!("{name}:unknown"),
        |address| {
            let symbol = if function.module == 1 {
                image
                    .symbols
                    .binary_search_by_key(&address, |(va, _)| *va)
                    .ok()
                    .and_then(|index| image.symbols.get(index))
                    .map(|(_, symbol)| symbol.as_str())
            } else {
                module.and_then(|module| module.names.as_deref()?.name_at(address))
            };
            symbol.map_or_else(
                || format!("{name}:fn_{address:x}"),
                // Rust symbols (legacy and v0) read as paths, without crate hashes.
                |symbol| format!("{name}:{:#}", rustc_demangle::demangle(symbol)),
            )
        },
    )
}

/// Threads by samples, each with its five hottest functions (self).
fn thread_rows(analysis: &Analysis, image: &crate::image::Image, top: usize) -> Vec<ThreadRow> {
    let total = analysis.aggregate.samples;
    let mut rows: Vec<ThreadRow> = analysis
        .aggregate
        .threads
        .iter()
        .map(|(tid, counts)| {
            // By label: copies of one function (same name at different addresses) are one row.
            let mut by_label: std::collections::HashMap<String, u64> = std::collections::HashMap::new();
            for (function, samples) in &counts.functions {
                *by_label.entry(label(image, &analysis.modules, *function)).or_insert(0) += samples;
            }
            let mut functions: Vec<_> = by_label.into_iter().collect();
            functions.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
            ThreadRow {
                tid: *tid,
                samples: counts.samples,
                percent: percent(counts.samples, total),
                functions: functions
                    .into_iter()
                    .take(5)
                    .map(|(label, samples)| ThreadFunction {
                        label,
                        samples,
                        percent: percent(samples, counts.samples),
                    })
                    .collect(),
            }
        })
        .collect();
    rows.sort_by(|a, b| b.samples.cmp(&a.samples).then(a.tid.cmp(&b.tid)));
    rows.truncate(top);
    rows
}

pub fn build(analysis: &Analysis, image: &crate::image::Image, top: usize) -> Result<Report, String> {
    if !(1..=10_000).contains(&top) {
        return Err("profile --top must be in 1..=10000".to_owned());
    }
    let samples = analysis.aggregate.samples;
    // Shares are of the samples kept, or with `--share total` of every sample read.
    let base = analysis.share_base();
    let mut functions: Vec<_> = analysis
        .aggregate
        .functions
        .iter()
        .map(|(function, counts)| FunctionRow {
            function: *function,
            label: label(image, &analysis.modules, *function),
            counts: *counts,
            self_percent: percent(counts.self_samples, base),
            total_percent: percent(counts.total_samples, base),
            events: Vec::new(),
            ratios: None,
        })
        .collect();
    functions.sort_by(|a, b| {
        b.counts
            .self_samples
            .cmp(&a.counts.self_samples)
            .then_with(|| b.counts.total_samples.cmp(&a.counts.total_samples))
            .then_with(|| a.function.cmp(&b.function))
    });
    let mut instructions: Vec<_> = analysis
        .aggregate
        .instructions
        .iter()
        .map(|((function, address), count)| InstructionRow {
            function: *function,
            address: *address,
            samples: *count,
            percent: percent(*count, base),
        })
        .collect();
    instructions
        .sort_by(|a, b| b.samples.cmp(&a.samples).then_with(|| (a.function, a.address).cmp(&(b.function, b.address))));
    let mut paths: Vec<_> = analysis
        .aggregate
        .paths
        .iter()
        .map(|(frames, count)| PathRow {
            frames: frames.clone(),
            samples: *count,
            percent: percent(*count, base),
            events: Vec::new(),
            ratios: None,
        })
        .collect();
    paths.sort_by(|a, b| b.samples.cmp(&a.samples).then_with(|| a.frames.cmp(&b.frames)));
    let mut blocks = super::blocks::collect(image, &analysis.aggregate);
    functions.truncate(top);
    instructions.truncate(top);
    blocks.truncate(top);
    paths.truncate(top);
    // A capture of several events: every row also counts each of them.
    for row in &mut functions {
        (row.events, row.ratios) = super::events::function_counts(analysis, &row.function);
    }
    for row in &mut paths {
        (row.events, row.ratios) = super::events::path_counts(analysis, &row.frames);
    }
    Ok(Report {
        schema_version: 1,
        header: analysis.header.clone(),
        footer: analysis.footer.clone(),
        samples,
        excluded_samples: analysis.excluded_samples,
        share_base: base,
        total_period: analysis.aggregate.total_period,
        ignored_samples: analysis.ignored_samples,
        unresolved_frames: analysis.unresolved_frames,
        incomplete: analysis.aggregate.incomplete,
        modules: analysis.modules.clone(),
        functions,
        instructions,
        blocks,
        paths,
        threads: thread_rows(analysis, image, top),
        warnings: analysis.warnings.iter().cloned().collect(),
        notes: analysis.notes.clone(),
        time_window: analysis.time_window.clone(),
        pt: pt_report(analysis, image, top),
        events: super::events::report(analysis, image, top),
    })
}

pub fn folded(analysis: &Analysis, image: &crate::image::Image, output: &mut dyn Write) -> io::Result<()> {
    if analysis.pt_aggregate.is_some() {
        return Err(io::Error::other("separate PT instruction reporting is not yet supported"));
    }
    let mut paths: Vec<_> = analysis.aggregate.paths.iter().collect();
    paths.sort_unstable_by_key(|(a, _)| *a);
    for (frames, count) in paths {
        let stack = frames
            .iter()
            .map(|frame| label(image, &analysis.modules, *frame).replace([';', '\n', '\r'], "_"))
            .collect::<Vec<_>>()
            .join(";");
        writeln!(output, "{stack} {count}")?;
    }
    Ok(())
}

#[allow(clippy::too_many_lines)] // Render both independent event sources in each report mode.
pub fn write(
    analysis: &Analysis,
    image: &crate::image::Image,
    top: usize,
    by: super::cli::GroupBy,
    json: bool,
    output: &mut dyn Write,
) -> Result<(), Box<dyn std::error::Error>> {
    if analysis.header.event == super::heap::EVENT && !matches!(by, super::cli::GroupBy::Line) {
        // A `live heap` snapshot weighs stacks by bytes, not CPU samples.
        return super::heap::render::snapshot(analysis, image, top, json, output);
    }
    if analysis.header.event == super::alloc::BYTES_EVENT || analysis.header.event == super::alloc::LIVE_EVENT {
        // One sample per call chain, weighted by bytes: only stacks and functions by bytes mean anything.
        if !matches!(by, super::cli::GroupBy::Function) {
            return Err(
                "a live alloc recording reports stacks and functions by bytes; --by is not supported for it".into()
            );
        }
        return super::alloc::render::snapshot(analysis, image, top, json, output);
    }
    if matches!(by, super::cli::GroupBy::Line) && !analysis.events.is_empty() {
        let rows = super::events::lines(analysis, image, top)?;
        if json {
            serde_json::to_writer_pretty(
                &mut *output,
                &serde_json::json!({ "events": super::events::report(analysis, image, top), "lines": rows }),
            )?;
            writeln!(output)?;
        } else if let Some(events) = super::events::report(analysis, image, top) {
            super::events::write_summary(&events, true, output)?;
            super::events::write_rows(&rows, output)?;
        }
        return Ok(());
    }
    if matches!(by, super::cli::GroupBy::Line) {
        let (mut lines, unresolved, truncated) = super::lines::collect(image, &analysis.aggregate)?;
        lines.truncate(top);
        let pt_lines = analysis
            .pt_aggregate
            .as_ref()
            .map(|aggregate| {
                let (mut rows, unresolved, truncated) = super::lines::collect(image, aggregate)?;
                rows.truncate(top);
                Ok::<_, String>((rows, unresolved, truncated))
            })
            .transpose()?;
        if json {
            let pt = pt_lines.as_ref().map(|(rows, unresolved, truncated)| {
                serde_json::json!({
                    "instruction_events": rows, "unresolved_events": unresolved,
                    "line_budget_exhausted": truncated, "incomplete": true
                })
            });
            serde_json::to_writer_pretty(
                &mut *output,
                &serde_json::json!({ "lines": lines, "unresolved_samples": unresolved, "line_budget_exhausted": truncated,
                "incomplete": analysis.aggregate.incomplete || truncated, "pt": pt,
                "time_window": analysis.time_window, "notes": analysis.notes }),
            )?;
            writeln!(output)?;
        } else {
            if let Some(window) = &analysis.time_window {
                window.write(output)?;
            }
            for row in lines {
                writeln!(output, "{:>7.2}% {:>10} {}:{}", row.percent, row.samples, row.file, row.line)?;
            }
            writeln!(output, "unresolved samples: {unresolved}; line budget exhausted: {truncated}")?;
            if let Some((rows, unresolved, truncated)) = pt_lines {
                writeln!(output, "reconstructed PT instruction events; not CPU samples or elapsed time")?;
                for row in rows {
                    writeln!(output, "{:>7.2}% {:>10} {}:{}", row.percent, row.samples, row.file, row.line)?;
                }
                writeln!(output, "unresolved PT events: {unresolved}; line budget exhausted: {truncated}")?;
            }
            for note in &analysis.notes {
                writeln!(output, "note: {note}")?;
            }
        }
        return Ok(());
    }
    let report = build(analysis, image, top)?;
    if json {
        serde_json::to_writer_pretty(&mut *output, &report)?;
        writeln!(output)?;
        return Ok(());
    }
    writeln!(
        output,
        "{} samples, {} lost, {} dropped; partial={}",
        report.samples, report.footer.lost, report.footer.dropped, report.incomplete
    )?;
    if report.excluded_samples > 0 {
        let read = report.samples.saturating_add(report.excluded_samples);
        writeln!(
            output,
            "excluded: {} samples ({:.2}% of {read} read); shares are of {} samples",
            report.excluded_samples,
            percent(report.excluded_samples, read),
            report.share_base
        )?;
    }
    if let Some(window) = &report.time_window {
        window.write(output)?;
    }
    if let Some(module) = report.modules.iter().find(|module| module.id == 1)
        && !module.path.is_empty()
    {
        writeln!(output, "target mapping: {}", module.path)?;
    }
    if let Some(events) = &report.events {
        let columns = matches!(by, super::cli::GroupBy::Function | super::cli::GroupBy::CallerPath);
        super::events::write_summary(events, columns, output)?;
    }
    match by {
        super::cli::GroupBy::Function if report.events.is_some() => {
            super::events::write_rows(report.events.as_ref().map_or(&[][..], |events| &events.functions), output)?;
        }
        super::cli::GroupBy::CallerPath if report.events.is_some() => {
            super::events::write_rows(report.events.as_ref().map_or(&[][..], |events| &events.paths), output)?;
        }
        super::cli::GroupBy::Function => {
            for row in &report.functions {
                writeln!(
                    output,
                    "{:>7.2}% self {:>7.2}% total {:>10} {}",
                    row.self_percent, row.total_percent, row.counts.self_samples, row.label
                )?;
            }
        }
        super::cli::GroupBy::Block => {
            for row in &report.blocks {
                writeln!(
                    output,
                    "{:>7.2}% {:>10} {:#x}..{:#x}{}",
                    row.percent,
                    row.samples,
                    row.start,
                    row.end,
                    if row.cfg_incomplete { " [incomplete CFG]" } else { "" }
                )?;
            }
        }
        super::cli::GroupBy::Instruction => {
            for row in &report.instructions {
                writeln!(output, "{:>7.2}% {:>10} {:#x}", row.percent, row.samples, row.address)?;
            }
        }
        super::cli::GroupBy::CallerPath => {
            for row in &report.paths {
                let stack = row
                    .frames
                    .iter()
                    .map(|frame| label(image, &analysis.modules, *frame))
                    .collect::<Vec<_>>()
                    .join(" -> ");
                writeln!(output, "{:>7.2}% {:>10} {stack}", row.percent, row.samples)?;
            }
        }
        super::cli::GroupBy::Thread => {
            for row in &report.threads {
                let hot = row
                    .functions
                    .iter()
                    .map(|function| format!("{} {:.1}%", function.label, function.percent))
                    .collect::<Vec<_>>()
                    .join(", ");
                writeln!(output, "{:>7.2}% {:>10} tid {:<8} {hot}", row.percent, row.samples, row.tid)?;
            }
        }
        super::cli::GroupBy::Line => unreachable!(),
        super::cli::GroupBy::Callsite | super::cli::GroupBy::Caller => {
            return Err("--by callsite and --by caller need --of; profile report reads them".into());
        }
    }
    if let Some(pt) = &report.pt {
        writeln!(
            output,
            "{} reconstructed PT instruction events; not CPU samples or elapsed time",
            pt.instruction_events
        )?;
        match by {
            super::cli::GroupBy::Function => {
                for row in &pt.functions {
                    writeln!(
                        output,
                        "{:>7.2}% self {:>7.2}% total {:>10} {}",
                        row.self_percent, row.total_percent, row.counts.self_samples, row.label
                    )?;
                }
            }
            super::cli::GroupBy::Block => {
                for row in &pt.blocks {
                    writeln!(output, "{:>7.2}% {:>10} {:#x}..{:#x}", row.percent, row.samples, row.start, row.end)?;
                }
            }
            super::cli::GroupBy::Instruction => {
                for row in &pt.instructions {
                    writeln!(output, "{:>7.2}% {:>10} {:#x}", row.percent, row.samples, row.address)?;
                }
            }
            super::cli::GroupBy::CallerPath => {
                for row in &pt.paths {
                    let stack = row
                        .frames
                        .iter()
                        .map(|frame| label(image, &analysis.modules, *frame))
                        .collect::<Vec<_>>()
                        .join(" -> ");
                    writeln!(output, "{:>7.2}% {:>10} {stack}", row.percent, row.samples)?;
                }
            }
            // PT instruction events carry no thread split.
            super::cli::GroupBy::Thread | super::cli::GroupBy::Callsite | super::cli::GroupBy::Caller => {}
            super::cli::GroupBy::Line => unreachable!(),
        }
    }
    for note in &report.notes {
        writeln!(output, "note: {note}")?;
    }
    for warning in &report.warnings {
        writeln!(output, "warning: {warning}")?;
    }
    Ok(())
}
