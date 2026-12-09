/*
 * XRef — profile diff over the windows two logs both label: the same blocks of one workload (#315)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Two recordings of one workload, each with its own log of labelled windows (a block height, a
//! step), compared over the windows whose labels both have, inside both recordings. A faster build
//! covers more of the input in the same span: comparing the same stretches of work keeps that
//! change of workload mix out of the diff. Each side's kept windows are read as one: the spans
//! between them are given as windows, and the rest of the run is what the diff compares.

use super::analyze::{self, Analysis};
use super::time_range::{Clock, TimeRange};
use crate::image::Image;
use std::collections::{BTreeSet, HashSet};
use std::fs::File;
use std::io::{BufReader, Write};
use std::path::Path;

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

/// The most windows read from one log.
const MAX_LOG_WINDOWS: usize = 1 << 20;

/// One side: its recording, the build it was recorded from, and its log.
pub struct Side<'a> {
    pub recording: &'a Path,
    pub image: &'a Image,
    pub log: &'a Path,
}

/// The windows of one side kept for the comparison.
#[derive(Debug, PartialEq)]
struct Kept {
    /// Windows the log gives, and those inside the recording.
    read: usize,
    inside: usize,
    /// Windows whose label the other side has too.
    matched: usize,
    /// The kept windows merged into disjoint spans `[begin, end)` on the recording's clock.
    spans: Vec<(u64, u64)>,
}

impl Kept {
    /// The spans around the kept ones: a recording read with them as windows has the samples of
    /// the kept ones as the rest of its run.
    fn gaps(&self) -> Vec<TimeRange> {
        let range = |from_ns, to_ns| TimeRange { from_ns, to_ns, clock: Clock::Recording, label: None };
        let mut gaps = Vec::with_capacity(self.spans.len() + 1);
        let mut at = 0;
        for &(begin, end) in &self.spans {
            if begin > at {
                gaps.push(range(at, Some(begin)));
            }
            at = end;
        }
        gaps.push(range(at, None));
        gaps
    }

    #[allow(clippy::cast_precision_loss)] // Seconds are for display.
    fn seconds(&self) -> f64 {
        self.spans.iter().map(|(begin, end)| end - begin).sum::<u64>() as f64 / 1e9
    }
}

/// The windows of each side inside its recording (`spans`: first and last sample) whose labels
/// the other side has too, and how many labels that is.
fn matched(windows: [&[TimeRange]; 2], spans: [(u64, u64); 2]) -> std::result::Result<(usize, [Kept; 2]), String> {
    let mut inside: [Vec<(&str, u64, u64)>; 2] = [Vec::new(), Vec::new()];
    for (side, name) in [(0, "BEFORE"), (1, "AFTER")] {
        let (first, last) = spans[side];
        for window in windows[side] {
            let label = window.label.as_deref().ok_or_else(|| {
                format!(
                    "a window of {name} has no label to match: list FROM TO LABEL, or put {{label}} in --log-pattern"
                )
            })?;
            let end = window.to_ns.ok_or_else(|| format!("window {label} of {name} has no end"))?;
            if window.clock == Clock::Recording && window.from_ns >= first && end <= last.saturating_add(1) {
                inside[side].push((label, window.from_ns, end));
            }
        }
    }
    let labels = |side: usize| inside[side].iter().map(|(label, ..)| *label).collect::<HashSet<_>>();
    let common: HashSet<&str> = labels(0).intersection(&labels(1)).copied().collect();
    if common.is_empty() {
        return Err("no label has a window inside both recordings".into());
    }
    let kept = |side: usize| {
        let mut kept: Vec<(u64, u64)> = inside[side]
            .iter()
            .filter(|(label, ..)| common.contains(label))
            .map(|&(_, begin, end)| (begin, end))
            .collect();
        let count = kept.len();
        kept.sort_unstable();
        let mut spans: Vec<(u64, u64)> = Vec::new();
        for (begin, end) in kept {
            match spans.last_mut() {
                Some(last) if begin <= last.1 => last.1 = last.1.max(end),
                _ => spans.push((begin, end)),
            }
        }
        Kept { read: windows[side].len(), inside: inside[side].len(), matched: count, spans }
    };
    Ok((common.len(), [kept(0), kept(1)]))
}

/// The samples of `side` in its kept windows, read as one, and the samples read in all.
fn analyze_kept(
    side: &Side<'_>,
    kept: &Kept,
    options: &super::focus::SampleOptions,
) -> std::result::Result<(Analysis, u64), String> {
    let gaps = kept.gaps();
    if gaps.len() > super::timeline::MAX_WINDOWS {
        return Err(format!(
            "{}: the matched windows form {} separate spans; at most {} can be read at once",
            side.recording.display(),
            gaps.len() - 1,
            super::timeline::MAX_WINDOWS - 1
        ));
    }
    let mut input = BufReader::new(File::open(side.recording).map_err(|error| error.to_string())?);
    let mut parts =
        analyze::analyze_parts(&mut input, side.image, &BTreeSet::new(), (None, false), &gaps, true, options)?;
    let read = parts.iter().map(|part| part.aggregate.samples).sum();
    let kept = parts.pop().ok_or("the recording was not analyzed")?;
    if kept.aggregate.samples == 0 {
        return Err(format!("{}: no samples in the matched windows", side.recording.display()));
    }
    Ok((kept, read))
}

/// `profile diff BEFORE AFTER --windows-before LOG --windows-after LOG`: the two compared over
/// the windows both logs label inside both recordings, by `view` (rows, JSON, smallest change).
pub fn diff(
    sides: &[Side<'_>; 2],
    pattern: Option<&str>,
    view: (usize, bool, f64),
    options: &super::focus::SampleOptions,
    out: &mut dyn Write,
) -> Result {
    let (top, json, min_delta) = view;
    // Without `{label}` a log line's window is named by its line number, which means nothing
    // in the other run's log.
    if let Some(pattern) = pattern
        && !super::windows_file::has_label(pattern)?
    {
        return Err(
            "--log-pattern needs a {label} (a block height, a step) to match the windows of the two logs".into()
        );
    }
    let mut windows = Vec::with_capacity(2);
    let mut spans = [(0, 0); 2];
    for (index, side) in sides.iter().enumerate() {
        // A block that took no time has an empty window: it is left out, not an error.
        windows.push(super::windows_file::read_up_to(side.log, pattern, MAX_LOG_WINDOWS, true)?);
        let mut input = BufReader::new(File::open(side.recording)?);
        spans[index] = analyze::sample_span(&mut input)?
            .ok_or_else(|| format!("{}: no CPU samples to select by time", side.recording.display()))?;
    }
    let (labels, [before_kept, after_kept]) = matched([&windows[0], &windows[1]], spans)?;
    let (mut before, before_read) = analyze_kept(&sides[0], &before_kept, options)?;
    let (mut after, after_read) = analyze_kept(&sides[1], &after_kept, options)?;
    let cross_build = before.header.image_sha256 != after.header.image_sha256;
    let mut buffer = Vec::new();
    // One section per event both recordings sampled, as a diff without windows prints.
    super::events::diff(
        sides[0].image,
        sides[1].image,
        &mut before,
        &mut after,
        cross_build,
        top,
        json,
        min_delta,
        &mut buffer,
    )?;
    let recording = |analysis: &Analysis| analysis.time_window.as_ref().map_or(0.0, |window| window.recording_seconds);
    if json {
        let coverage = |kept: &Kept, analysis: &Analysis, read: u64| {
            serde_json::json!({
                "windows": kept.read, "inside_recording": kept.inside, "matched": kept.matched,
                "seconds": kept.seconds(), "recording_seconds": recording(analysis),
                "samples": analysis.aggregate.samples, "samples_read": read,
            })
        };
        let mut value: serde_json::Value = serde_json::from_slice(&buffer)?;
        value["matched_windows"] = serde_json::json!({
            "labels": labels,
            "before": coverage(&before_kept, &before, before_read),
            "after": coverage(&after_kept, &after, after_read),
        });
        serde_json::to_writer_pretty(&mut *out, &value)?;
        writeln!(out)?;
        return Ok(());
    }
    writeln!(out, "matched windows: {labels} labels inside both recordings")?;
    for (name, kept, analysis, read) in
        [("before", &before_kept, &before, before_read), ("after", &after_kept, &after, after_read)]
    {
        #[allow(clippy::cast_precision_loss)] // A share for display.
        let share = analysis.aggregate.samples as f64 * 100.0 / read.max(1) as f64;
        writeln!(
            out,
            "{name}: {} of {} windows ({} inside the recording), {:.1} s of {:.1} s, {} of {read} samples ({share:.1}%)",
            kept.matched,
            kept.read,
            kept.inside,
            kept.seconds(),
            recording(analysis),
            analysis.aggregate.samples,
        )?;
    }
    out.write_all(&buffer)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{Clock, Kept, TimeRange, matched};

    fn window(label: &str, from_ns: u64, to_ns: u64) -> TimeRange {
        TimeRange { from_ns, to_ns: Some(to_ns), clock: Clock::Recording, label: Some(label.to_owned()) }
    }

    #[test]
    fn keeps_the_labels_both_recordings_have_and_merges_them() {
        // BEFORE recorded 100..=400 and covers blocks 1-3 in it; AFTER, faster, recorded
        // 1000..=1300 and covers 1-5. Block 0 is before both recordings.
        let before = [window("0", 0, 100), window("1", 100, 200), window("2", 200, 300), window("3", 300, 400)];
        let after = [
            window("0", 900, 1000),
            window("1", 1000, 1050),
            window("2", 1050, 1100),
            window("3", 1100, 1150),
            window("5", 1200, 1250),
            window("4", 1150, 1200),
        ];
        let (labels, [b, a]) = matched([&before, &after], [(100, 400), (1000, 1300)]).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(labels, 3);
        assert_eq!(b, Kept { read: 4, inside: 3, matched: 3, spans: vec![(100, 400)] });
        assert_eq!(a, Kept { read: 6, inside: 5, matched: 3, spans: vec![(1000, 1150)] });
        let gaps: Vec<_> = a.gaps().iter().map(|gap| (gap.from_ns, gap.to_ns)).collect();
        assert_eq!(gaps, [(0, Some(1000)), (1150, None)]);
        assert!((a.seconds() - 150e-9).abs() < 1e-12);
    }

    #[test]
    fn a_gap_in_the_labels_splits_the_span_and_windows_need_labels() {
        let before = [window("1", 10, 20), window("2", 20, 30), window("3", 30, 40)];
        let after = [window("1", 10, 20), window("3", 30, 40)];
        let (_, [b, _]) = matched([&before, &after], [(0, 100), (0, 100)]).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(b.spans, [(10, 20), (30, 40)]);
        let unlabelled = [TimeRange { label: None, ..window("1", 10, 20) }];
        assert!(matched([&unlabelled, &after], [(0, 100), (0, 100)]).is_err_and(|e| e.contains("no label")));
        assert!(matched([&before, &after], [(0, 5), (0, 5)]).is_err_and(|e| e.contains("inside both")));
    }
}
