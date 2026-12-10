/*
 * XRef — the samples of a recording split by time in one pass
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Each window keeps the samples between its two times, and the rest of the run keeps those
//! outside every window. The windows' times cut the run into buckets; a sample finds its bucket
//! by binary search, so a report of many windows reads the recording once.

use super::time_range::{Clock, Merged, Rest, TimeRange, TimeWindow};

/// Windows reported from one recording at most.
pub const MAX_WINDOWS: usize = 1000;

/// Windows read as one report at most (`--merge-windows`): a slow-block log of a long run lists
/// thousands; they share their parts, so only the reported parts count against `MAX_WINDOWS`.
pub const MAX_MERGED_WINDOWS: usize = 1 << 20;

struct Span {
    begin: u64,
    end: u64,
    clock: Clock,
    label: Option<String>,
    /// The part that keeps the span's samples: its own, or the one its windows are merged into.
    part: usize,
}

pub struct Timeline {
    spans: Vec<Span>,
    /// Distinct window times in order: bucket `k` holds the times from `edges[k - 1]` to before
    /// `edges[k]`, bucket 0 those before the first and the last bucket those from the last on.
    edges: Vec<u64>,
    /// The parts (the windows in order, then the rest) that keep the samples of each bucket.
    covers: Vec<Vec<usize>>,
    /// Samples in each bucket.
    counts: Vec<u64>,
    rest: bool,
    first: u64,
    last: u64,
    lost_untimed: u64,
    /// With windows read as one: the label of each part (none when all are merged into one).
    merged: Option<Vec<Option<String>>>,
}

impl Timeline {
    /// The windows `ranges`, and with `rest` the rest of the run, over a recording whose samples
    /// span `span` (first and last time).
    pub fn new(ranges: &[TimeRange], rest: bool, span: Option<(u64, u64)>) -> Result<Self, String> {
        let (first, last) = span.ok_or("the recording has no CPU samples to select by time")?;
        if last == 0 {
            return Err(
                "the samples of this recording carry no timestamps; selecting samples by time needs them".into()
            );
        }
        if ranges.len() > MAX_WINDOWS {
            return Err(format!("{} windows given; at most {MAX_WINDOWS} are reported at once", ranges.len()));
        }
        let spans = resolve(ranges, (first, last), |index, _| Ok(index))?;
        Ok(Self::over(spans, rest, (first, last), None))
    }

    /// The windows `ranges` read as one part, or with `by_label` as one part per label (in the
    /// order the labels first come), over a recording whose samples span `span` (#368).
    pub fn merged(ranges: &[TimeRange], by_label: bool, span: Option<(u64, u64)>) -> Result<Self, String> {
        let (first, last) = span.ok_or("the recording has no CPU samples to select by time")?;
        if last == 0 {
            return Err(
                "the samples of this recording carry no timestamps; selecting samples by time needs them".into()
            );
        }
        if ranges.len() > MAX_MERGED_WINDOWS {
            return Err(format!("{} windows given; at most {MAX_MERGED_WINDOWS} are merged", ranges.len()));
        }
        let mut labels: Vec<Option<String>> = Vec::new();
        let mut index_of: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
        let spans = resolve(ranges, (first, last), |_, range| {
            if !by_label {
                return Ok(0);
            }
            let name = range
                .label
                .as_deref()
                .ok_or("a window has no label to merge by: list FROM TO LABEL, or put {label} in --log-pattern")?;
            Ok(*index_of.entry(name.to_owned()).or_insert_with(|| {
                labels.push(Some(name.to_owned()));
                labels.len() - 1
            }))
        })?;
        if !by_label {
            labels.push(None);
        }
        if labels.len() > MAX_WINDOWS {
            return Err(format!("{} labels given; at most {MAX_WINDOWS} are reported at once", labels.len()));
        }
        Ok(Self::over(spans, false, (first, last), Some(labels)))
    }

    /// The timeline of `spans` over the samples from `first` to `last`.
    fn over(spans: Vec<Span>, rest: bool, (first, last): (u64, u64), merged: Option<Vec<Option<String>>>) -> Self {
        let mut edges: Vec<u64> = spans.iter().flat_map(|span| [span.begin, span.end]).collect();
        edges.sort_unstable();
        edges.dedup();
        let mut covers: Vec<Vec<usize>> = vec![Vec::new(); edges.len() + 1];
        for span in &spans {
            let (from, to) = buckets(&edges, span);
            for bucket in covers.iter_mut().take(to + 1).skip(from) {
                if !bucket.contains(&span.part) {
                    bucket.push(span.part);
                }
            }
        }
        if rest {
            for bucket in covers.iter_mut().filter(|bucket| bucket.is_empty()) {
                bucket.push(spans.len());
            }
        }
        Self { counts: vec![0; covers.len()], spans, edges, covers, rest, first, last, lost_untimed: 0, merged }
    }

    /// The windows (or the parts they are merged into), then the rest of the run when asked for.
    pub fn parts(&self) -> usize {
        self.merged.as_ref().map_or(self.spans.len(), Vec::len) + usize::from(self.rest)
    }

    fn bucket(&self, timestamp: u64) -> usize {
        self.edges.partition_point(|&edge| edge <= timestamp)
    }

    /// The parts that keep a sample at `timestamp`, which is counted.
    pub fn sample(&mut self, timestamp: u64) -> &[usize] {
        let bucket = self.bucket(timestamp);
        self.counts[bucket] += 1;
        &self.covers[bucket]
    }

    /// The parts that keep a sample of a further event at `timestamp`; it is not counted, the
    /// counts are of the leading event's samples.
    pub fn covering(&self, timestamp: u64) -> &[usize] {
        &self.covers[self.bucket(timestamp)]
    }

    /// The parts a loss at `timestamp` falls in; a loss without a time falls in none and is counted apart.
    pub fn lost(&mut self, timestamp: u64, count: u64) -> &[usize] {
        if timestamp == 0 {
            self.lost_untimed = self.lost_untimed.saturating_add(count);
            return &[];
        }
        &self.covers[self.bucket(timestamp)]
    }

    /// What `part` kept, with `lost` samples lost in it.
    #[allow(clippy::cast_precision_loss)] // Seconds are for display; the selection used exact nanoseconds.
    pub fn window(&self, part: usize, lost: u64) -> TimeWindow {
        let since = |ns: u64| (i128::from(ns) - i128::from(self.first)) as f64 / 1e9;
        let recording_seconds = since(self.last);
        let sum = |range: std::ops::Range<usize>| self.counts.get(range).map_or(0, |counts| counts.iter().sum());
        if let Some(labels) = &self.merged {
            return self.merged_window(part, labels.get(part).cloned().flatten(), lost);
        }
        let Some(span) = self.spans.get(part) else {
            let samples_in_windows = self
                .covers
                .iter()
                .zip(&self.counts)
                .filter(|(covers, _)| !covers.contains(&part))
                .map(|(_, count)| count)
                .sum();
            return TimeWindow {
                label: None,
                from_seconds: 0.0,
                to_seconds: recording_seconds,
                from_clock_ns: self.first,
                to_clock_ns: self.last,
                recording_seconds,
                samples_clock_ns: (self.first, self.last),
                samples_before: 0,
                samples_after: 0,
                lost,
                lost_untimed: self.lost_untimed,
                rest: Some(Rest { windows: self.spans.len(), samples_in_windows, import_spans: None }),
                merged: None,
                clock: Clock::Recording,
            };
        };
        let (from, to) = buckets(&self.edges, span);
        // A window without an end runs to the last sample.
        let end = if span.end == self.last.saturating_add(1) { self.last } else { span.end };
        TimeWindow {
            label: span.label.clone(),
            from_seconds: since(span.begin),
            to_seconds: since(end),
            from_clock_ns: span.begin,
            to_clock_ns: end,
            recording_seconds,
            samples_clock_ns: (self.first, self.last),
            samples_before: sum(0..from),
            samples_after: sum(to + 1..self.counts.len()),
            lost,
            lost_untimed: self.lost_untimed,
            rest: None,
            merged: None,
            clock: span.clock,
        }
    }

    /// What the windows merged into `part` kept: from the first one's start to the last one's end,
    /// the seconds of the run they cover and the samples outside them.
    #[allow(clippy::cast_precision_loss)] // Seconds are for display; the selection used exact nanoseconds.
    fn merged_window(&self, part: usize, label: Option<String>, lost: u64) -> TimeWindow {
        let since = |ns: u64| (i128::from(ns) - i128::from(self.first)) as f64 / 1e9;
        let end_of_run = self.last.saturating_add(1);
        let members: Vec<&Span> = self.spans.iter().filter(|span| span.part == part).collect();
        // The members clipped to the samples, merged where they overlap.
        let mut inside: Vec<(u64, u64)> = members
            .iter()
            .map(|span| (span.begin.max(self.first), span.end.min(end_of_run)))
            .filter(|(begin, end)| begin < end)
            .collect();
        let windows_inside = inside.len();
        inside.sort_unstable();
        let mut covered = 0u64;
        let mut open: Option<(u64, u64)> = None;
        for (begin, end) in inside {
            match &mut open {
                Some(current) if begin <= current.1 => current.1 = current.1.max(end),
                _ => {
                    covered += open.map_or(0, |(begin, end)| end - begin);
                    open = Some((begin, end));
                }
            }
        }
        covered += open.map_or(0, |(begin, end)| end - begin);
        let begin = members.iter().map(|span| span.begin).min().unwrap_or(self.first).max(self.first);
        let end = members.iter().map(|span| span.end).max().unwrap_or(self.last).min(self.last);
        let kept: u64 = self
            .covers
            .iter()
            .zip(&self.counts)
            .filter(|(covers, _)| covers.contains(&part))
            .map(|(_, count)| count)
            .sum();
        TimeWindow {
            label,
            from_seconds: since(begin),
            to_seconds: since(end),
            from_clock_ns: begin,
            to_clock_ns: end,
            recording_seconds: since(self.last),
            samples_clock_ns: (self.first, self.last),
            samples_before: 0,
            samples_after: 0,
            lost,
            lost_untimed: self.lost_untimed,
            rest: None,
            merged: Some(Merged {
                windows: members.len(),
                windows_inside,
                seconds: covered as f64 / 1e9,
                samples_outside: self.counts.iter().sum::<u64>() - kept,
            }),
            clock: Clock::Recording,
        }
    }
}

/// The spans of `ranges` over the samples from `first` to `last`, each kept by the part `part_of`
/// gives (from its index and range).
fn resolve(
    ranges: &[TimeRange],
    (first, last): (u64, u64),
    mut part_of: impl FnMut(usize, &TimeRange) -> Result<usize, String>,
) -> Result<Vec<Span>, String> {
    ranges
        .iter()
        .enumerate()
        .map(|(index, range)| {
            let (begin, end) = range.resolve(first, last)?;
            Ok(Span { begin, end, clock: range.clock, label: range.label.clone(), part: part_of(index, range)? })
        })
        .collect()
}

/// The first and last bucket of a span: from the one starting at its begin to the one ending at
/// its end. An empty span (begin not before end) has none: the last comes before the first.
fn buckets(edges: &[u64], span: &Span) -> (usize, usize) {
    let from = edges.partition_point(|&edge| edge <= span.begin);
    let to = edges.partition_point(|&edge| edge < span.end);
    (from, to.max(from.saturating_sub(1)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clock(from_ns: u64, to_ns: u64, label: &str) -> TimeRange {
        TimeRange { from_ns, to_ns: Some(to_ns), clock: Clock::Recording, label: Some(label.into()) }
    }

    #[test]
    fn keeps_the_span_from_the_first_sample_and_counts_each_side() -> Result<(), String> {
        let range = TimeRange::from_flags(Some(10), Some(20))?.ok_or("range")?;
        let mut timeline = Timeline::new(&[range], false, Some((1000, 1100)))?;
        let kept: Vec<_> =
            [1000, 1009, 1010, 1019, 1020, 1100].into_iter().filter(|&t| !timeline.sample(t).is_empty()).collect();
        assert_eq!(kept, [1010, 1019]);
        assert!(!timeline.lost(1015, 1).is_empty() && timeline.lost(1020, 1).is_empty());
        assert_eq!(timeline.lost(0, 4), [0_usize; 0], "a loss without a time falls in no part");
        let window = timeline.window(0, 3);
        assert_eq!((window.samples_before, window.samples_after, window.lost, window.lost_untimed), (2, 2, 3, 4));
        assert!((window.from_seconds - 10e-9).abs() < 1e-15 && (window.recording_seconds - 100e-9).abs() < 1e-15);
        assert!(
            Timeline::new(&[TimeRange::default()], false, Some((0, 0)))
                .is_err_and(|error| error.contains("carry no timestamps"))
        );
        assert!(Timeline::new(&[TimeRange::default()], false, None).is_err());
        // Without --to the span runs to the last sample, which is kept.
        let open = TimeRange::from_flags(Some(50), None)?.ok_or("range")?;
        let mut timeline = Timeline::new(&[open], false, Some((1000, 1100)))?;
        assert!(!timeline.sample(1100).is_empty() && timeline.sample(1049).is_empty());
        assert_eq!(timeline.window(0, 0).to_clock_ns, 1100);
        Ok(())
    }

    #[test]
    fn splits_overlapping_windows_and_the_rest_in_one_pass() -> Result<(), String> {
        let ranges = [clock(100, 200, "a"), clock(150, 300, "b"), clock(500, 600, "c"), clock(700, 700, "empty")];
        let mut timeline = Timeline::new(&ranges, true, Some((50, 900)))?;
        assert_eq!(timeline.parts(), 5);
        let rest = 4;
        let mut seen = Vec::new();
        for time in [50, 99, 100, 149, 150, 199, 200, 299, 300, 499, 500, 599, 600, 700, 900] {
            seen.push((time, timeline.sample(time).to_vec()));
        }
        let parts = |time| seen.iter().find(|(at, _)| *at == time).map(|(_, parts)| parts.clone()).unwrap_or_default();
        assert_eq!(parts(50), [rest]);
        assert_eq!(parts(100), [0]);
        assert_eq!(parts(150), [0, 1]);
        assert_eq!(parts(200), [1]);
        assert_eq!(parts(300), [rest]);
        assert_eq!(parts(599), [2]);
        assert_eq!(parts(700), [rest], "an empty window keeps nothing");
        let b = timeline.window(1, 0);
        assert_eq!((b.samples_before, b.samples_after, b.label.as_deref()), (4, 7, Some("b")));
        let empty = timeline.window(3, 0);
        assert_eq!(empty.samples_before + empty.samples_after, 15);
        let rest_window = timeline.window(rest, 0);
        assert_eq!(rest_window.rest, Some(Rest { windows: 4, samples_in_windows: 8, import_spans: None }));
        assert!(timeline.lost(120, 1) == [0] && timeline.lost(800, 1) == [rest]);
        assert!(Timeline::new(&vec![clock(1, 2, "x"); MAX_WINDOWS + 1], false, Some((1, 9))).is_err());
        Ok(())
    }
}
