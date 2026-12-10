/*
 * XRef — time spans of a recording (`profile report --from/--to`, `--time-from/--time-to`, `--windows`)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */
use serde::Serialize;
use std::io::{self, Write};

/// The clock a span is given on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Clock {
    /// Seconds counted from the first sample of the recording (`--from`, `--to`).
    #[default]
    FirstSample,
    /// The recording's own clock: the sample times `perf script` prints (`--time-from`, `--windows`).
    Recording,
}

/// A span of a recording a report keeps.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TimeRange {
    pub from_ns: u64,
    pub to_ns: Option<u64>,
    pub clock: Clock,
    /// What the span is (a block, a step), printed with it.
    pub label: Option<String>,
}

/// The span a report kept, with the samples left out on each side.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct TimeWindow {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// The span in seconds from the first sample.
    pub from_seconds: f64,
    pub to_seconds: f64,
    /// The span on the recording's clock.
    pub from_clock_ns: u64,
    pub to_clock_ns: u64,
    pub recording_seconds: f64,
    /// The first and last sample of the recording on its clock.
    #[serde(skip)]
    pub samples_clock_ns: (u64, u64),
    pub samples_before: u64,
    pub samples_after: u64,
    /// Samples lost within the span (the footer counts the whole recording).
    pub lost: u64,
    /// Samples lost at no recorded time (live captures write losses so), which may fall in the span.
    pub lost_untimed: u64,
    /// Set for the rest of the run: the samples outside every window given.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rest: Option<Rest>,
    /// Set for windows read as one (`--windows` with `--merge-windows`): the span runs from the
    /// first window's start to the last one's end, and only the samples inside a window are kept.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub merged: Option<Merged>,
    #[serde(skip)]
    pub clock: Clock,
}

/// Windows read as one: how many, and what of the run they cover (#368).
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Merged {
    pub windows: usize,
    /// Windows with time inside the recording's samples.
    pub windows_inside: usize,
    /// Seconds of the run the windows cover, overlaps counted once.
    pub seconds: f64,
    /// Samples outside every window, left out.
    pub samples_outside: u64,
}

/// The rest of a run: what was left out of it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Rest {
    pub windows: usize,
    /// Samples in the windows, which the rest leaves out.
    pub samples_in_windows: u64,
    /// The spans the import kept, when it kept only some (`profile import --windows`): the rest is
    /// then what of them lies outside the windows.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub import_spans: Option<usize>,
}

impl TimeRange {
    /// The range of `--from` and `--to`, when either is given.
    pub fn from_flags(from: Option<u64>, to: Option<u64>) -> Result<Option<Self>, String> {
        Self::flags(from, to, Clock::FirstSample, ("--from", "--to"))
    }

    /// The range of `--time-from` and `--time-to`, when either is given.
    pub fn clock_flags(from: Option<u64>, to: Option<u64>) -> Result<Option<Self>, String> {
        Self::flags(from, to, Clock::Recording, ("--time-from", "--time-to"))
    }

    /// The range of two flags named `names` on `clock`, when either is given.
    pub fn flags(
        from: Option<u64>,
        to: Option<u64>,
        clock: Clock,
        names: (&str, &str),
    ) -> Result<Option<Self>, String> {
        if from.is_none() && to.is_none() {
            return Ok(None);
        }
        let from_ns = from.unwrap_or(0);
        if to.is_some_and(|to| to <= from_ns) {
            return Err(format!("{} must be later than {}", names.1, names.0));
        }
        Ok(Some(Self { from_ns, to_ns: to, clock, label: None }))
    }

    /// The bounds `[begin, end)` on the recording's clock, over a recording whose samples span
    /// `first..=last`. Without an end the span runs to the last sample.
    pub fn resolve(&self, first: u64, last: u64) -> Result<(u64, u64), String> {
        let end_of_run = last.saturating_add(1);
        match self.clock {
            Clock::FirstSample => {
                let begin = first.checked_add(self.from_ns).ok_or("--from is out of range")?;
                let end = match self.to_ns {
                    Some(to) => first.checked_add(to).ok_or("--to is out of range")?,
                    None => end_of_run,
                };
                Ok((begin, end))
            }
            Clock::Recording => Ok((self.from_ns, self.to_ns.unwrap_or(end_of_run))),
        }
    }
}

/// A time on the recording's clock as `perf script` prints it: seconds with microseconds.
pub fn clock_text(ns: u64) -> String {
    format!("{}.{:06}", ns / 1_000_000_000, ns % 1_000_000_000 / 1000)
}

impl TimeWindow {
    /// Why the span kept no samples, on the clock it was given on: a time on another clock (the
    /// wall clock for the monotonic one) shows as a span outside the samples' own.
    pub fn empty(&self) -> String {
        if self.clock == Clock::Recording {
            return format!(
                "no samples between {} s and {} s on the recording clock; its samples run from {} s to {} s",
                clock_text(self.from_clock_ns),
                clock_text(self.to_clock_ns),
                clock_text(self.samples_clock_ns.0),
                clock_text(self.samples_clock_ns.1)
            );
        }
        format!(
            "no samples between {:.3} s and {:.3} s; the recording spans {:.3} s from its first sample",
            self.from_seconds, self.to_seconds, self.recording_seconds
        )
    }

    /// The lines a text report prints for the span.
    pub fn write(&self, output: &mut dyn Write) -> io::Result<()> {
        let name = self.label.as_ref().map_or_else(String::new, |label| format!(" {label}"));
        if let Some(merged) = &self.merged {
            let plural = if merged.windows == 1 { "" } else { "s" };
            let share =
                if self.recording_seconds > 0.0 { merged.seconds * 100.0 / self.recording_seconds } else { 0.0 };
            writeln!(
                output,
                "merged windows{name}: {} window{plural} ({} inside the recording) covering {:.3} s of {:.3} s from the \
                 first sample ({share:.1}%); {} samples outside them left out, {} lost in them",
                merged.windows,
                merged.windows_inside,
                merged.seconds,
                self.recording_seconds,
                merged.samples_outside,
                self.lost
            )?;
        } else if let Some(rest) = &self.rest {
            let plural = if rest.windows == 1 { "" } else { "s" };
            writeln!(
                output,
                "rest of the run: {:.3} s from the first sample outside {} window{plural}; {} samples in them left out, \
                 {} lost outside them",
                self.recording_seconds, rest.windows, rest.samples_in_windows, self.lost
            )?;
            if let Some(spans) = rest.import_spans {
                let plural = if spans == 1 { "" } else { "s" };
                writeln!(
                    output,
                    "rest of the run: only the samples within {spans} time span{plural} were imported; the rest is \
                     what of them lies outside the windows"
                )?;
            }
        } else if self.clock == Clock::Recording {
            writeln!(
                output,
                "time window{name}: {} s to {} s on the recording clock, {:.3} s to {:.3} s of {:.3} s from the first \
                 sample; {} samples before it and {} after left out, {} lost in it",
                clock_text(self.from_clock_ns),
                clock_text(self.to_clock_ns),
                self.from_seconds,
                self.to_seconds,
                self.recording_seconds,
                self.samples_before,
                self.samples_after,
                self.lost
            )?;
        } else {
            writeln!(
                output,
                "time window{name}: {:.3} s to {:.3} s of {:.3} s from the first sample; {} samples before it and {} \
                 after left out, {} lost in it",
                self.from_seconds,
                self.to_seconds,
                self.recording_seconds,
                self.samples_before,
                self.samples_after,
                self.lost
            )?;
        }
        if self.lost_untimed > 0 {
            let what = if self.rest.is_some() { "rest of the run" } else { "time window" };
            writeln!(output, "{what}: {} samples lost at no recorded time may fall in it", self.lost_untimed)?;
        }
        Ok(())
    }
}

/// Seconds as `12`, `2.5`, `2.5s` or `500ms`, in nanoseconds.
pub fn parse_seconds(text: &str) -> Result<u64, String> {
    let (number, scale) = text
        .strip_suffix("ms")
        .map_or_else(|| (text.strip_suffix('s').unwrap_or(text), 1_000_000_000_u64), |value| (value, 1_000_000_u64));
    scaled(number, scale).ok_or_else(|| format!("invalid time {text:?}: use seconds such as 12, 2.5 or 500ms"))
}

/// A decimal number (`12`, `2.5`, `.25`) of units of `scale` nanoseconds, in nanoseconds; no more
/// fraction digits than the unit has below a nanosecond.
pub fn scaled(number: &str, scale: u64) -> Option<u64> {
    let (whole, fraction) = number.split_once('.').unwrap_or((number, ""));
    let digits = scale.ilog10() as usize;
    if whole.is_empty() && fraction.is_empty()
        || !whole.bytes().chain(fraction.bytes()).all(|byte| byte.is_ascii_digit())
        || fraction.len() > digits
    {
        return None;
    }
    let whole = if whole.is_empty() { 0 } else { whole.parse::<u64>().ok()? };
    let fraction = if fraction.is_empty() {
        0
    } else {
        fraction.parse::<u64>().ok()? * 10_u64.pow(u32::try_from(digits - fraction.len()).ok()?)
    };
    whole.checked_mul(scale)?.checked_add(fraction)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_seconds_and_milliseconds() {
        assert_eq!(parse_seconds("12"), Ok(12_000_000_000));
        assert_eq!(parse_seconds("2.5s"), Ok(2_500_000_000));
        assert_eq!(parse_seconds(".25"), Ok(250_000_000));
        assert_eq!(parse_seconds("500ms"), Ok(500_000_000));
        assert_eq!(parse_seconds("1.5ms"), Ok(1_500_000));
        // A time on perf's clock, as `perf script` prints it.
        assert_eq!(parse_seconds("5021.250125"), Ok(5_021_250_125_000));
        for bad in ["", "s", "-1", "1e3", "1.0000000001", "1.5.2", "1m", "99999999999999999999"] {
            assert!(parse_seconds(bad).is_err(), "{bad}");
        }
        assert_eq!(scaled("10023", 1_000_000), Some(10_023_000_000));
        assert_eq!(scaled("1796688000014638433", 1), Some(1_796_688_000_014_638_433));
        assert_eq!(scaled("1.5", 1), None);
    }

    #[test]
    fn flags_make_a_range_on_their_clock() -> Result<(), String> {
        assert_eq!(TimeRange::from_flags(None, None)?, None);
        assert_eq!(TimeRange::from_flags(None, Some(7))?, Some(TimeRange { to_ns: Some(7), ..TimeRange::default() }));
        let error = TimeRange::clock_flags(Some(5), Some(5)).err().unwrap_or_default();
        assert_eq!(error, "--time-to must be later than --time-from");
        assert!(TimeRange::from_flags(Some(5), Some(4)).is_err());
        let relative = TimeRange::from_flags(Some(10), Some(20))?.ok_or("range")?;
        assert_eq!(relative.resolve(1000, 1100)?, (1010, 1020));
        let clock = TimeRange::clock_flags(Some(1050), None)?.ok_or("range")?;
        assert_eq!(clock.resolve(1000, 1100)?, (1050, 1101));
        assert_eq!(clock_text(5_021_250_125_789), "5021.250125");
        Ok(())
    }
}
