/*
 * XRef — what `profile import` keeps: the samples within time windows, up to a sample limit
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! The samples `profile import` writes: those within the time windows asked for, each widened by a
//! margin, or all of them, up to a sample limit.

use super::cli::TimeArgs;
use super::time_range::{TimeRange, clock_text, parse_seconds};
use clap::Args;
use std::path::PathBuf;

/// The most samples an import writes unless `--max-samples` says otherwise.
pub const MAX_SAMPLES: u64 = 10_000_000;

/// The samples `profile import` keeps.
#[derive(Clone, Debug, Args)]
pub struct CutArgs {
    /// Keep only the samples from this time on the recording's clock, in seconds as `perf script` prints them.
    #[arg(long, value_parser = parse_seconds)]
    pub time_from: Option<u64>,
    /// Keep only the samples before this time on the recording's clock.
    #[arg(long, value_parser = parse_seconds)]
    pub time_to: Option<u64>,
    /// Keep only the samples within the time windows of this file, one per line: FROM TO [LABEL] on the
    /// recording's clock.
    #[arg(long, conflicts_with_all = ["time_from", "time_to"])]
    pub windows: Option<PathBuf>,
    /// Read the windows from the lines of the --windows file (a log) this pattern matches, as with
    /// `profile report`.
    #[arg(long, requires = "windows")]
    pub log_pattern: Option<String>,
    /// Widen each window by this much on both sides (seconds, as 2 or 500ms).
    #[arg(long, value_parser = parse_seconds)]
    pub margin: Option<u64>,
    /// Refuse a recording with more samples to keep than this.
    #[arg(long, default_value_t = MAX_SAMPLES, value_parser = clap::value_parser!(u64).range(1..))]
    pub max_samples: u64,
}

/// Every sample, up to the default limit: what an import without these flags keeps.
impl Default for CutArgs {
    fn default() -> Self {
        Self {
            time_from: None,
            time_to: None,
            windows: None,
            log_pattern: None,
            margin: None,
            max_samples: MAX_SAMPLES,
        }
    }
}

impl CutArgs {
    /// What an import with these flags keeps.
    pub fn admission(&self) -> Result<Admission, String> {
        let time = TimeArgs {
            time_from: self.time_from,
            time_to: self.time_to,
            windows: self.windows.clone(),
            log_pattern: self.log_pattern.clone(),
            ..TimeArgs::default()
        };
        let ranges = time.ranges()?;
        if ranges.is_empty() && self.margin.is_some() {
            return Err("--margin widens the windows of --time-from/--time-to or --windows: give them too".into());
        }
        let spans = (!ranges.is_empty()).then(|| spans(&ranges, self.margin.unwrap_or(0)));
        Ok(Admission { spans, max_samples: self.max_samples, ..Admission::all() })
    }
}

/// The windows widened by `margin`, in time order, merged where they meet: `[begin, end)` on the
/// recording's clock, `u64::MAX` for a window without an end.
fn spans(ranges: &[TimeRange], margin: u64) -> Vec<(u64, u64)> {
    let mut spans: Vec<(u64, u64)> = ranges
        .iter()
        .map(|range| {
            (range.from_ns.saturating_sub(margin), range.to_ns.map_or(u64::MAX, |to| to.saturating_add(margin)))
        })
        .collect();
    spans.sort_unstable();
    let mut merged: Vec<(u64, u64)> = Vec::with_capacity(spans.len());
    for (begin, end) in spans {
        match merged.last_mut() {
            Some(last) if begin <= last.1 => last.1 = last.1.max(end),
            _ => merged.push((begin, end)),
        }
    }
    merged
}

/// Whether `time` falls in one of the disjoint `spans`, in time order.
fn within(spans: &[(u64, u64)], time: u64) -> bool {
    let index = spans.partition_point(|span| span.1 <= time);
    spans.get(index).is_some_and(|span| span.0 <= time)
}

/// Which samples of the process an import writes, and how many it kept and left out.
#[derive(Clone, Debug)]
pub struct Admission {
    /// The spans whose samples are kept; every sample when none.
    pub spans: Option<Vec<(u64, u64)>>,
    max_samples: u64,
    pub kept: u64,
    pub left_out: u64,
    /// The first and last sample of the process on the recording's clock, kept or not.
    seen: Option<(u64, u64)>,
}

impl Admission {
    /// Every sample, up to the default limit.
    pub const fn all() -> Self {
        Self { spans: None, max_samples: MAX_SAMPLES, kept: 0, left_out: 0, seen: None }
    }

    /// Whether the time windows keep a sample of the process taken at `timestamp`.
    pub fn keeps(&mut self, timestamp: Option<u64>) -> Result<bool, String> {
        let Some(spans) = &self.spans else { return Ok(true) };
        let time = timestamp
            .ok_or("the recording's samples carry no timestamps; keeping time windows at import needs them")?;
        self.seen = Some(self.seen.map_or((time, time), |(first, last)| (first.min(time), last.max(time))));
        if within(spans, time) {
            return Ok(true);
        }
        self.left_out += 1;
        Ok(false)
    }

    /// Count a sample about to be written; an error past the limit.
    pub fn count(&mut self) -> Result<(), String> {
        if self.kept >= self.max_samples {
            return Err(if self.spans.is_some() {
                format!(
                    "the time windows hold more than {} samples: narrow them, or raise --max-samples",
                    self.max_samples
                )
            } else {
                format!(
                    "the recording has more than {} samples to import: raise --max-samples, or keep only time \
                     windows with --time-from/--time-to or --windows",
                    self.max_samples
                )
            });
        }
        self.kept += 1;
        Ok(())
    }

    /// Whether to write a loss at `timestamp` (0: a loss at no recorded time, which is kept).
    pub fn lost(&self, timestamp: u64) -> bool {
        timestamp == 0 || self.spans.as_ref().is_none_or(|spans| within(spans, timestamp))
    }

    /// Why nothing was kept when the windows left out every sample of the process: the samples'
    /// own span, to compare with the windows (a wall-clock time shows as a span outside it).
    pub fn nothing_within(&self) -> Option<String> {
        let spans = self.spans.as_ref()?;
        let (first, last) = self.seen?;
        Some(format!(
            "no samples of the process within the {} time span{} asked for; its samples run from {} s to {} s on the \
             recording clock",
            spans.len(),
            if spans.len() == 1 { "" } else { "s" },
            clock_text(first),
            clock_text(last)
        ))
    }

    /// What a time cut kept, for the line `profile import` prints.
    pub fn summary(&self) -> Option<String> {
        let spans = self.spans.as_ref()?;
        Some(format!(
            "kept {} sample{} within {} time span{} on the recording clock; left out {} outside them",
            self.kept,
            if self.kept == 1 { "" } else { "s" },
            spans.len(),
            if spans.len() == 1 { "" } else { "s" },
            self.left_out
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn range(from: u64, to: Option<u64>) -> TimeRange {
        TimeRange { from_ns: from, to_ns: to, clock: super::super::time_range::Clock::Recording, label: None }
    }

    #[test]
    fn widens_and_merges_the_windows() {
        let merged = spans(&[range(50, Some(60)), range(10, Some(20)), range(22, Some(30))], 2);
        assert_eq!(merged, vec![(8, 32), (48, 62)]);
        assert_eq!(spans(&[range(5, None), range(1, Some(3))], 10), vec![(0, u64::MAX)]);
        for (time, expected) in [(7, false), (8, true), (31, true), (32, false), (47, false), (61, true), (62, false)] {
            assert_eq!(within(&merged, time), expected, "{time}");
        }
    }

    #[test]
    fn counts_what_it_keeps_and_stops_at_the_limit() -> Result<(), String> {
        let mut cut = Admission { spans: Some(vec![(10, 20)]), max_samples: 2, ..Admission::all() };
        assert!(!cut.keeps(Some(5))?);
        assert!(cut.keeps(Some(10))? && cut.keeps(Some(19))?);
        cut.count()?;
        cut.count()?;
        assert!(cut.count().is_err_and(|error| error.starts_with("the time windows hold more than 2")));
        assert!(!cut.keeps(Some(25))?);
        assert_eq!((cut.kept, cut.left_out), (2, 2));
        assert_eq!(
            cut.summary().as_deref(),
            Some("kept 2 samples within 1 time span on the recording clock; left out 2 outside them")
        );
        assert!(cut.lost(0) && cut.lost(12) && !cut.lost(30));
        assert!(cut.keeps(None).is_err());
        let mut all = Admission { max_samples: 1, ..Admission::all() };
        assert!(all.keeps(None)?);
        all.count()?;
        assert!(all.count().is_err_and(|error| error.contains("raise --max-samples")));
        assert_eq!((all.summary(), all.nothing_within()), (None, None));
        Ok(())
    }
}
