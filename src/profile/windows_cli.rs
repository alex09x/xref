/*
 * XRef — `profile report` and `profile diff` over time windows of a recording
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A report per window, and the comparison of each window with the rest of the run, with another
//! window or with another recording, from one pass over each recording.

use super::analyze::{self, Analysis};
use super::cli::GroupBy;
use super::time_range::{TimeRange, TimeWindow};
use crate::image::Image;
use std::collections::BTreeSet;
use std::fs::File;
use std::io::{self, BufReader, Write};
use std::path::Path;

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

/// `profile report --windows`: a report per window, by `view` (rows, grouping, JSON, the event
/// that leads).
pub fn report(
    image: &Image,
    path: &Path,
    within: &BTreeSet<u64>,
    ranges: &[TimeRange],
    view: (usize, GroupBy, bool, Option<&str>),
    options: &super::focus::SampleOptions,
    out: &mut dyn Write,
) -> Result {
    let (top, by, json, sort) = view;
    let mut input = BufReader::new(File::open(path)?);
    let mut analyses = analyze::analyze_parts(&mut input, image, within, (None, false), ranges, false, options)?;
    if let Some(event) = sort {
        for analysis in &mut analyses {
            super::events::lead(analysis, event)?;
        }
    }
    let mut values = Vec::new();
    for (index, analysis) in analyses.iter().enumerate() {
        if json {
            let mut buffer = Vec::new();
            super::report::write(analysis, image, top, by, true, &mut buffer)?;
            values.push(serde_json::from_slice::<serde_json::Value>(&buffer)?);
        } else {
            heading(index, analyses.len(), out)?;
            super::report::write(analysis, image, top, by, false, out)?;
        }
    }
    if json {
        write_json(&serde_json::json!({ "windows": values }), out)?;
    }
    Ok(())
}

/// `profile report --windows --merge-windows`: the windows of `source` (a file, and the log
/// pattern its lines are read by) read as one analysis, or with `by_label` one per label (#368).
pub fn merged(
    image: &Image,
    path: &Path,
    within: &BTreeSet<u64>,
    source: (&Path, Option<&str>),
    by_label: bool,
    options: &super::focus::SampleOptions,
) -> std::result::Result<Vec<Analysis>, String> {
    let (windows, pattern) = source;
    // Without `{label}` a log line's window is named by its line number: one report per line.
    if by_label
        && let Some(pattern) = pattern
        && !super::windows_file::has_label(pattern)?
    {
        return Err("--by-label needs a {label} in --log-pattern (a phase, a step)".into());
    }
    // A block that took no time has an empty window: it is left out, not an error.
    let ranges = super::windows_file::read_up_to(windows, pattern, super::timeline::MAX_MERGED_WINDOWS, true)?;
    let mut input = BufReader::new(File::open(path).map_err(|error| format!("{}: {error}", path.display()))?);
    let analyses = analyze::analyze_merged(&mut input, image, within, &ranges, by_label, options)?;
    if analyses.iter().all(|analysis| analysis.aggregate.samples == 0 && analysis.ignored_samples == 0) {
        let plural = if ranges.len() == 1 { "" } else { "s" };
        return Err(format!("no samples in the {} window{plural} of {}", ranges.len(), windows.display()));
    }
    Ok(analyses)
}

/// One report per label of windows read as one, each by `render`: in text after a heading with the
/// label, in JSON as `{"labels": [{"label", "report"}]}`. A label whose windows kept no samples says
/// so and has no report.
pub fn per_label(
    analyses: &[Analysis],
    json: bool,
    out: &mut dyn Write,
    mut render: impl FnMut(&Analysis, &mut dyn Write) -> Result,
) -> Result {
    let count = analyses.len();
    let mut values = Vec::with_capacity(count);
    for (index, analysis) in analyses.iter().enumerate() {
        let label = analysis.time_window.as_ref().and_then(|window| window.label.clone()).unwrap_or_default();
        let empty = analysis.aggregate.samples == 0;
        if json {
            let report = if empty {
                serde_json::Value::Null
            } else {
                let mut buffer = Vec::new();
                render(analysis, &mut buffer)?;
                serde_json::from_slice(&buffer)?
            };
            values.push(serde_json::json!({ "label": label, "time_window": analysis.time_window, "report": report }));
            continue;
        }
        if index > 0 {
            writeln!(out)?;
        }
        writeln!(out, "--- label {label} ({} of {count}) ---", index + 1)?;
        if empty {
            if let Some(window) = &analysis.time_window {
                window.write(out)?;
            }
            writeln!(out, "no samples in these windows")?;
            continue;
        }
        render(analysis, out)?;
    }
    if json {
        write_json(&serde_json::json!({ "labels": values }), out)?;
    }
    Ok(())
}

/// The recordings `profile diff` compares by time.
pub struct Sides<'a> {
    pub before: &'a Path,
    /// Without it, the windows are of BEFORE and compared with the rest of it (or with `base`).
    pub after: Option<&'a Path>,
    /// The build AFTER was recorded from, when it is another.
    pub other: Option<&'a Image>,
    /// The windows of AFTER, or of BEFORE when there is no AFTER; none: all of AFTER.
    pub ranges: Vec<TimeRange>,
    /// The window of BEFORE compared with; none: all of BEFORE, or the rest of the one recording.
    pub base: Option<TimeRange>,
    /// The windows came from a file: a comparison per window, however many.
    pub listed: bool,
}

/// `profile diff` by time: each window compared with BEFORE's samples, by `view` (rows, JSON,
/// smallest change shown).
#[allow(clippy::too_many_lines)] // Each side read, then each window compared, in one place.
pub fn diff(
    image: &Image,
    sides: &Sides<'_>,
    view: (usize, bool, f64),
    options: &super::focus::SampleOptions,
    out: &mut dyn Write,
) -> Result {
    let (top, json, min_delta) = view;
    let open = |path: &Path| File::open(path).map(BufReader::new);
    let none = BTreeSet::new();
    let (mut baseline, windows, after_image) = match sides.after {
        None => {
            if sides.ranges.is_empty() {
                return Err("with one recording, give the windows to compare with the rest of it: --time-from and \
                            --time-to, or --windows"
                    .into());
            }
            if sides.other.is_some() {
                return Err("--other is the build of AFTER: give the AFTER recording too".into());
            }
            let mut ranges = sides.ranges.clone();
            ranges.extend(sides.base.clone());
            let mut input = open(sides.before)?;
            let mut parts = analyze::analyze_parts(
                &mut input,
                image,
                &none,
                (None, false),
                &ranges,
                sides.base.is_none(),
                options,
            )?;
            let baseline = parts.pop().ok_or("the recording was not analyzed")?;
            (baseline, parts, image)
        }
        Some(after) => {
            let baseline = analyze::analyze_selected(
                &mut open(sides.before)?,
                image,
                &none,
                None,
                false,
                sides.base.clone(),
                options,
            )?;
            let after_image = sides.other.unwrap_or(image);
            let parts = analyze::analyze_parts(
                &mut open(after)?,
                after_image,
                &none,
                (None, false),
                &sides.ranges,
                false,
                options,
            )?;
            (baseline, parts, after_image)
        }
    };
    if let Some(rest) = baseline.time_window.as_mut().and_then(|window| window.rest.as_mut()) {
        rest.import_spans = baseline.header.kept_spans.as_ref().map(Vec::len);
    }
    if baseline.aggregate.samples == 0 {
        return Err(match &baseline.time_window {
            Some(window) if window.rest.is_some() => "the rest of the run has no samples: the windows cover all of it",
            _ => "the samples of BEFORE to compare with are none",
        }
        .into());
    }
    let cross_build = baseline.header.image_sha256 != after_image_sha(&windows);
    let mut values = Vec::new();
    for (index, window) in windows.iter().enumerate() {
        let empty = window.aggregate.samples == 0;
        if empty
            && !sides.listed
            && let Some(span) = &window.time_window
        {
            return Err(span.empty().into());
        }
        let mut buffer = Vec::new();
        if !empty {
            super::diff::write(image, after_image, &baseline, window, cross_build, top, json, min_delta, &mut buffer)?;
        }
        if json {
            let mut value = if empty {
                serde_json::json!({ "rows": [], "note": "no samples in the window" })
            } else {
                serde_json::from_slice(&buffer)?
            };
            value["after_window"] = serde_json::to_value(&window.time_window)?;
            value["before_window"] = serde_json::to_value(&baseline.time_window)?;
            values.push(value);
        } else {
            if sides.listed {
                heading(index, windows.len(), out)?;
            }
            side("after", window.time_window.as_ref(), out)?;
            side("before", baseline.time_window.as_ref(), out)?;
            if empty {
                writeln!(out, "no samples in the window")?;
            } else {
                out.write_all(&buffer)?;
            }
        }
    }
    if json {
        match values.pop() {
            Some(value) if !sides.listed => write_json(&value, out)?,
            last => {
                values.extend(last);
                write_json(&serde_json::json!({ "windows": values }), out)?;
            }
        }
    }
    Ok(())
}

/// The image the windows were read against (all are of one recording).
fn after_image_sha(windows: &[Analysis]) -> &str {
    windows.first().map_or("", |analysis| analysis.header.image_sha256.as_str())
}

/// The line that starts the result of each window of a list.
fn heading(index: usize, count: usize, out: &mut dyn Write) -> io::Result<()> {
    if index > 0 {
        writeln!(out)?;
    }
    writeln!(out, "--- window {} of {count} ---", index + 1)
}

/// What one side of a comparison read, each line led by the side's name.
fn side(name: &str, window: Option<&TimeWindow>, out: &mut dyn Write) -> io::Result<()> {
    let Some(window) = window else { return writeln!(out, "{name}: the whole recording") };
    let mut lines = Vec::new();
    window.write(&mut lines)?;
    for line in String::from_utf8_lossy(&lines).lines() {
        writeln!(out, "{name}: {line}")?;
    }
    Ok(())
}

fn write_json(value: &serde_json::Value, out: &mut dyn Write) -> Result {
    serde_json::to_writer_pretty(&mut *out, value)?;
    writeln!(out)?;
    Ok(())
}
