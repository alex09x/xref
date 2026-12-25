/*
 * XRef — `stat diff`: counter totals of two sides of runs, the change and each side's spread
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */
#![allow(clippy::cast_precision_loss)] // Means and percentages of counter totals, for reading.

use super::report::{OPERATION, StatReport, grouped};
use serde::Serialize;
use std::io::Write;
use std::path::{Path, PathBuf};

/// The runs of one side for one event.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Side {
    pub runs: usize,
    pub mean: f64,
    pub min: u64,
    pub max: u64,
    /// (max - min) / mean, in percent; 0 for one run.
    pub spread_pct: f64,
}

impl Side {
    pub fn of(totals: &[u64]) -> Option<Self> {
        let min = *totals.iter().min()?;
        let max = *totals.iter().max()?;
        let mean = totals.iter().map(|&value| value as f64).sum::<f64>() / totals.len() as f64;
        let spread_pct = if mean > 0.0 { (max - min) as f64 * 100.0 / mean } else { 0.0 };
        Some(Self { runs: totals.len(), mean, min, max, spread_pct })
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct EventDiff {
    pub event: String,
    pub a: Side,
    pub b: Side,
    /// (mean B - mean A) / mean A, in percent.
    pub change_pct: Option<f64>,
    /// `separate`: every run of one side is below every run of the other; `overlap`: the ranges
    /// meet, so the change is within the runs' spread; `single_run`: one run on a side shows no spread.
    pub ranges: &'static str,
}

#[derive(Clone, Debug, Serialize)]
pub struct StatDiff {
    pub operation: &'static str,
    pub a: Vec<String>,
    pub b: Vec<String>,
    pub events: Vec<EventDiff>,
    pub warnings: Vec<String>,
}

pub fn load(path: &Path) -> Result<StatReport, String> {
    let text = std::fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let report: StatReport = serde_json::from_str(&text)
        .map_err(|error| format!("{}: not a live stat --json report ({error})", path.display()))?;
    if report.operation != OPERATION {
        return Err(format!("{}: operation {:?}, expected {OPERATION}", path.display(), report.operation));
    }
    Ok(report)
}

/// Compares the totals of the runs of side A with those of side B.
pub fn compare(a: &[(PathBuf, StatReport)], b: &[(PathBuf, StatReport)]) -> StatDiff {
    let mut warnings = Vec::new();
    let all = || a.iter().chain(b);
    for (path, report) in all() {
        if report.multiplexed {
            warnings.push(format!("{}: multiplexed counters; their scaled estimates are compared", path.display()));
        }
    }
    if let Some((_, first)) = all().next()
        && all().any(|(_, report)| report.kernel != first.kernel || report.scope != first.scope)
    {
        warnings.push("the runs differ in scope or in counting the kernel".to_owned());
    }
    // Every event once, in the order the runs name them.
    let mut names: Vec<&String> = Vec::new();
    for name in all().flat_map(|(_, report)| &report.events) {
        if !names.contains(&name) {
            names.push(name);
        }
    }
    let mut events = Vec::new();
    for name in names {
        let totals = |side: &[(PathBuf, StatReport)]| -> Option<Vec<u64>> {
            side.iter()
                .map(|(_, report)| {
                    report.total.iter().find(|count| &count.event == name).map(super::report::Count::total)
                })
                .collect()
        };
        let (Some(a_totals), Some(b_totals)) = (totals(a), totals(b)) else {
            warnings.push(format!("{name} is not counted in every run"));
            continue;
        };
        let (Some(a_side), Some(b_side)) = (Side::of(&a_totals), Side::of(&b_totals)) else { continue };
        let change_pct = (a_side.mean > 0.0).then_some((b_side.mean - a_side.mean) * 100.0 / a_side.mean);
        let ranges = if a_side.runs < 2 || b_side.runs < 2 {
            "single_run"
        } else if a_side.max < b_side.min || b_side.max < a_side.min {
            "separate"
        } else {
            "overlap"
        };
        events.push(EventDiff { event: name.clone(), a: a_side, b: b_side, change_pct, ranges });
    }
    let paths = |side: &[(PathBuf, StatReport)]| side.iter().map(|(path, _)| path.display().to_string()).collect();
    StatDiff { operation: "stat_diff", a: paths(a), b: paths(b), events, warnings }
}

/// A mean as a whole count.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // A non-negative mean of u64 totals.
fn whole(mean: f64) -> String {
    grouped(mean.round() as u64)
}

pub fn render(diff: &StatDiff, out: &mut dyn Write) -> std::io::Result<()> {
    writeln!(out, "stat diff: A {} runs, B {} runs", diff.a.len(), diff.b.len())?;
    writeln!(
        out,
        "{:<16}  {:>18}  {:>18}  {:>9}  {:>9}  {:>9}  ranges",
        "event", "A mean", "B mean", "change", "spread A", "spread B"
    )?;
    for event in &diff.events {
        let change = event.change_pct.map_or_else(|| "n/a".to_owned(), |pct| format!("{pct:+.3}%"));
        let spread = |side: &Side| if side.runs < 2 { "n/a".to_owned() } else { format!("{:.3}%", side.spread_pct) };
        writeln!(
            out,
            "{:<16}  {:>18}  {:>18}  {:>9}  {:>9}  {:>9}  {}",
            event.event,
            whole(event.a.mean),
            whole(event.b.mean),
            change,
            spread(&event.a),
            spread(&event.b),
            event.ranges.replace('_', " ")
        )?;
    }
    for warning in &diff.warnings {
        writeln!(out, "warning: {warning}")?;
    }
    Ok(())
}

pub fn run(args: &super::args::StatDiffArgs, out: &mut dyn Write) -> Result<(), Box<dyn std::error::Error>> {
    let (a, b) = args.sides()?;
    let read = |paths: &[PathBuf]| -> Result<Vec<(PathBuf, StatReport)>, String> {
        paths.iter().map(|path| load(path).map(|report| (path.clone(), report))).collect()
    };
    let diff = compare(&read(a)?, &read(b)?);
    if args.json {
        serde_json::to_writer(&mut *out, &diff)?;
        writeln!(out)?;
    } else {
        render(&diff, out)?;
    }
    Ok(())
}
