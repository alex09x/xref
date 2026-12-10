/*
 * XRef — Binary analysis
 * Copyright (c) 2026 Alexander Panasenko
 *
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

use std::collections::BTreeSet;
use std::fs::{File, OpenOptions};
use std::io::{BufReader, Write};

use super::{analyze, annotate, cli::ProfileCommand, diff, report};
use crate::image::Image;

#[allow(clippy::too_many_lines)] // One arm per offline profile command, each choosing its analysis.
pub fn run(
    image: &Image,
    bin: &std::path::Path,
    command: ProfileCommand,
    out: &mut dyn Write,
) -> Result<(), Box<dyn std::error::Error>> {
    match command {
        ProfileCommand::Report {
            profile,
            top,
            by,
            json,
            folded,
            within,
            window,
            merge_windows,
            by_label,
            time,
            of,
            exclude,
            share,
            depth,
            sort,
        } => {
            check_report(image, top, by)?;
            let sort = sort.as_deref();
            let callsite = matches!(by, super::cli::GroupBy::Callsite);
            let (within, options) = super::focus::options(image, by, &of, &within, &exclude, depth)?;
            if by_label && time.windows.is_none() {
                return Err("--by-label merges the windows of a --windows file by their labels".into());
            }
            let view = View { by, of: &of, options: &options, within: &within, top, json, callsite };
            let share_total = share == super::cli::Share::Total;
            if merge_windows && let Some(windows) = &time.windows {
                if by_label && folded.is_some() {
                    return Err("--folded writes the stacks of one span: leave out --by-label".into());
                }
                let source = (windows.as_path(), time.log_pattern.as_deref());
                let mut reports = super::windows_cli::merged(image, &profile, &within, source, by_label, &options)?;
                for report in &mut reports {
                    report.share_total = share_total;
                    if let Some(event) = sort {
                        super::events::lead(report, event)?;
                    }
                }
                if !by_label {
                    let one = reports.first().ok_or("the recording was not analyzed")?;
                    return render(one, image, &view, folded.as_deref(), out);
                }
                return super::windows_cli::per_label(&reports, json, out, |one, out| {
                    render(one, image, &view, None, out)
                });
            }
            if (callsite || options.mode.is_some()) && time.windows.is_some() {
                return Err("--of reports one span: give it with --time-from and --time-to".into());
            }
            if time.windows.is_some() {
                if folded.is_some() {
                    return Err("--folded writes the stacks of one span: give it with --time-from and --time-to".into());
                }
                let ranges = time.ranges()?;
                let view = (top, by, json, sort);
                return super::windows_cli::report(image, &profile, &within, &ranges, view, &options, out);
            }
            let time = time.range()?;
            let mut input = BufReader::new(File::open(profile)?);
            let mut analysis =
                analyze::analyze_selected(&mut input, image, &within, window, merge_windows, time, &options)?;
            analysis.share_total = share_total;
            if let Some(event) = sort {
                super::events::lead(&mut analysis, event)?;
            }
            render(&analysis, image, &view, folded.as_deref(), out)
        }
        ProfileCommand::Annotate { profile, function, c, json, min_samples, percent } => {
            if image.metadata.arm64 {
                return Err(
                    "profile annotate disassembles x86-64 code; an arm64 image supports profile report and diff".into(),
                );
            }
            let mut input = BufReader::new(File::open(profile)?);
            let analysis = analyze::analyze(&mut input, image, &BTreeSet::new())?;
            refuse_weighted(&analysis.header.event)?;
            annotate::write(&analysis, image, &function, c, json, min_samples, percent, out)
        }
        ProfileCommand::Diff {
            before,
            after,
            other,
            top,
            json,
            by: _,
            min_delta,
            exclude,
            time,
            before_from,
            before_to,
            windows_before,
            windows_after,
        } => {
            let exclude =
                exclude.iter().map(|spec| super::focus::Pattern::parse(spec)).collect::<Result<Vec<_>, _>>()?;
            let options = super::focus::SampleOptions { exclude, ..super::focus::SampleOptions::default() };
            let other_image = other.as_ref().map(|path| Image::load_for_profile(path)).transpose()?;
            if let Some(after) = &after {
                let sha = |image: &Image| {
                    use sha2::Digest;
                    crate::trace_analysis::index::hex_bytes(&sha2::Sha256::digest(&image.data))
                };
                diff::check_sides(
                    (&before, &diff::recorded_image(&before)?),
                    (after, &diff::recorded_image(after)?),
                    &sha(image),
                    other_image.as_ref().map(sha).as_deref(),
                )?;
            }
            // The same labelled windows of one workload on each side, from each side's own log.
            if let (Some(before_log), Some(after_log), Some(after)) = (&windows_before, &windows_after, &after) {
                use super::matched_windows::{Side, diff};
                let after_image = other_image.as_ref().unwrap_or(image);
                let sides = [
                    Side { recording: &before, image, log: before_log },
                    Side { recording: after, image: after_image, log: after_log },
                ];
                return diff(&sides, time.log_pattern.as_deref(), (top, json, min_delta), &options, out);
            }
            let ranges = time.ranges()?;
            let base = super::time_range::TimeRange::flags(
                before_from,
                before_to,
                super::time_range::Clock::Recording,
                ("--before-from", "--before-to"),
            )?;
            let after = match after {
                Some(after) if ranges.is_empty() && base.is_none() => after,
                after => {
                    let sides = super::windows_cli::Sides {
                        before: &before,
                        after: after.as_deref(),
                        other: other_image.as_ref(),
                        ranges,
                        base,
                        listed: time.windows.is_some(),
                    };
                    return super::windows_cli::diff(image, &sides, (top, json, min_delta), &options, out);
                }
            };
            let mut input_before = BufReader::new(File::open(before)?);
            let mut input_after = BufReader::new(File::open(after)?);
            let mut old =
                analyze::analyze_selected(&mut input_before, image, &BTreeSet::new(), None, false, None, &options)?;
            let new_image = other_image.as_ref().unwrap_or(image);
            let mut new =
                analyze::analyze_selected(&mut input_after, new_image, &BTreeSet::new(), None, false, None, &options)?;
            let cross_build = old.header.image_sha256 != new.header.image_sha256;
            super::events::diff(image, new_image, &mut old, &mut new, cross_build, top, json, min_delta, out)
        }
        ProfileCommand::Import { input, out: path, base, maps, target_path, pid, tids, cut } => {
            let keep = cut.admission()?;
            let options = super::import_text::Options {
                bin,
                input: &input,
                output: &path,
                base: base.as_deref(),
                maps: maps.as_deref(),
                target_path: target_path.as_deref(),
                pid,
                tids: &tids,
            };
            let kept = super::import_text::import(image, &options, keep)?;
            match kept.summary() {
                Some(summary) => writeln!(out, "profile imported to {}: {summary}", path.display())?,
                None => writeln!(out, "profile imported to {}", path.display())?,
            }
            Ok(())
        }
    }
}

/// How `profile report` shows an analysis: the grouping, the `--of` functions and their mode, the
/// `--within` functions, rows and JSON.
struct View<'a> {
    by: super::cli::GroupBy,
    of: &'a [String],
    options: &'a super::focus::SampleOptions,
    within: &'a BTreeSet<u64>,
    top: usize,
    json: bool,
    callsite: bool,
}

/// One report of `analysis` by `view`, with its folded stacks written to `folded` when asked.
fn render(
    analysis: &analyze::Analysis,
    image: &Image,
    view: &View<'_>,
    folded: Option<&std::path::Path>,
    out: &mut dyn Write,
) -> Result<(), Box<dyn std::error::Error>> {
    let heap = analysis.header.event == super::heap::EVENT;
    let alloc = super::heap::is_bytes_event(&analysis.header.event) && !heap;
    let off_cpu = analysis.header.event == super::sched::EVENT;
    // Checked before any output file is created.
    if alloc && !matches!(view.by, super::cli::GroupBy::Function) {
        return Err("a live alloc recording reports stacks and functions by bytes; --by is not supported for it".into());
    }
    if off_cpu && !matches!(view.by, super::cli::GroupBy::Function) {
        return Err("an off-CPU recording reports its stacks by time; --by is not supported for it".into());
    }
    if let Some(path) = folded {
        let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
        // Weighted recordings fold their stacks by weight (bytes, off-CPU nanoseconds); off-CPU
        // stacks keep the blocking library call, as in their report.
        if off_cpu {
            super::sched::render::folded(analysis, image, &mut file)?;
        } else if heap {
            super::heap::render::folded(analysis, image, &mut file)?;
        } else if alloc {
            super::alloc::render::folded(analysis, image, &mut file)?;
        } else {
            report::folded(analysis, image, &mut file)?;
        }
    }
    // For an allocation recording, `--within` keeps the stacks through those functions (the
    // analysis already filtered them); its report shows them by bytes, library callers kept.
    if heap && !view.within.is_empty() {
        // A heap subtree: what each callee of the `--within` functions holds.
        return super::heap::render::callees(analysis, image, view.within, view.top, view.json, out);
    }
    if off_cpu {
        return super::sched::render::snapshot(analysis, image, view.top, view.json, out);
    }
    if view.callsite {
        if heap || alloc {
            return Err("--by callsite reads CPU samples".into());
        }
        return super::callsite::write(analysis, image, view.of, view.top, view.json, out);
    }
    if let Some(mode) = view.options.mode {
        if heap || alloc {
            return Err("--of reads CPU samples".into());
        }
        return focus(analysis, mode, view, out);
    }
    report::write(analysis, image, view.top, view.by, view.json, out)
}

/// The `--of` rows of `analysis`; windows read as one also say what of the run they cover (#368).
fn focus(
    analysis: &analyze::Analysis,
    mode: super::focus::Mode,
    view: &View<'_>,
    out: &mut dyn Write,
) -> Result<(), Box<dyn std::error::Error>> {
    let merged = analysis.time_window.as_ref().filter(|window| window.merged.is_some());
    let Some(window) = merged else {
        return super::focus::write(analysis, mode, view.top, view.json, out);
    };
    if !view.json {
        window.write(out)?;
        return super::focus::write(analysis, mode, view.top, false, out);
    }
    let mut buffer = Vec::new();
    super::focus::write(analysis, mode, view.top, true, &mut buffer)?;
    let mut value: serde_json::Value = serde_json::from_slice(&buffer)?;
    value["time_window"] = serde_json::to_value(window)?;
    serde_json::to_writer_pretty(&mut *out, &value)?;
    writeln!(out)?;
    Ok(())
}

/// `--top` and `--by` the image can be reported with.
fn check_report(image: &Image, top: usize, by: super::cli::GroupBy) -> Result<(), String> {
    if top == 0 || top > 10_000 {
        return Err("--top must be between 1 and 10000".into());
    }
    if image.metadata.arm64
        && !matches!(by, super::cli::GroupBy::Function | super::cli::GroupBy::CallerPath | super::cli::GroupBy::Thread)
    {
        return Err(
            "an arm64 image is read for functions only: --by block, line and instruction need x86-64 code".into()
        );
    }
    Ok(())
}

/// Annotation counts CPU samples per instruction; a weighted recording (bytes, off-CPU time) has
/// one record per stack, whose leaf is the allocator or the blocking call.
fn refuse_weighted(event: &str) -> Result<(), String> {
    if super::heap::is_bytes_event(event) || event == super::sched::EVENT {
        return Err(format!("profile annotate needs CPU samples; {event} recordings are read with profile report"));
    }
    Ok(())
}
