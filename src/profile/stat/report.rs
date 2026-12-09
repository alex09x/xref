/*
 * XRef — `live stat` report: per-thread counter totals, JSON and text
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */
use serde::{Deserialize, Serialize};
use std::io::Write;

/// The `operation` of a `live stat` report.
pub const OPERATION: &str = "live_stat";

/// One counter's total.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Count {
    pub event: String,
    /// What the counter counted while it ran.
    pub value: u64,
    pub time_enabled_ns: u64,
    pub time_running_ns: u64,
    /// `value` scaled by enabled over running time, when the counter was multiplexed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub estimate: Option<u64>,
}

impl Count {
    /// The counter shared the PMU with others and ran only part of the time it was enabled.
    pub const fn multiplexed(&self) -> bool {
        self.time_running_ns < self.time_enabled_ns
    }

    /// The total to compare: the estimate of a multiplexed counter, else the value.
    pub fn total(&self) -> u64 {
        self.estimate.unwrap_or(self.value)
    }

    /// Adds `other` (the same event); times add up so a multiplexed part stays visible.
    pub fn add(&mut self, other: &Self) {
        let scaled = self.estimate.is_some() || other.estimate.is_some();
        self.estimate = scaled.then(|| self.total().saturating_add(other.total()));
        self.value = self.value.saturating_add(other.value);
        self.time_enabled_ns = self.time_enabled_ns.saturating_add(other.time_enabled_ns);
        self.time_running_ns = self.time_running_ns.saturating_add(other.time_running_ns);
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ThreadCounts {
    pub tid: u32,
    pub comm: String,
    /// The thread had exited when counting ended.
    pub exited: bool,
    pub counts: Vec<Count>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct StatReport {
    pub schema_version: u32,
    pub tool: String,
    pub tool_version: String,
    pub operation: String,
    pub pid: u32,
    pub comm: String,
    /// `process`: every thread with the threads it creates; `threads`: the --tid threads alone.
    pub scope: String,
    /// The counters include the threads each counted thread created after counting started.
    pub inherit: bool,
    /// Kernel code was counted too (`--kernel`); otherwise user space only.
    pub kernel: bool,
    pub events: Vec<String>,
    pub elapsed_ns: u64,
    pub stop_reason: String,
    pub threads: Vec<ThreadCounts>,
    pub total: Vec<Count>,
    /// Threads seen in the process after counting started (counted in their creator's line); a
    /// thread that lived between two looks is not seen.
    pub threads_created_after_attach: usize,
    pub multiplexed: bool,
    #[serde(default)]
    pub warnings: Vec<String>,
}

impl StatReport {
    /// Sums the threads into `total` and sets `multiplexed`.
    pub fn sum(&mut self) {
        self.total = self.events.iter().map(|event| Count { event: event.clone(), ..Count::default() }).collect();
        for thread in &self.threads {
            for count in &thread.counts {
                if let Some(total) = self.total.iter_mut().find(|total| total.event == count.event) {
                    total.add(count);
                }
            }
        }
        self.multiplexed = self.threads.iter().flat_map(|thread| &thread.counts).any(Count::multiplexed);
    }
}

/// `1 thread`, `3 threads`.
pub fn threads(count: usize) -> String {
    if count == 1 { "1 thread".to_owned() } else { format!("{count} threads") }
}

/// `1234567` as `1,234,567`.
pub fn grouped(value: u64) -> String {
    let digits = value.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

/// A cell: the value, marked `*` when its counter was multiplexed.
fn cell(count: Option<&Count>) -> String {
    count.map_or_else(String::new, |count| {
        if count.multiplexed() { format!("{}*", grouped(count.total())) } else { grouped(count.value) }
    })
}

/// Counted only part of the time, as a percentage.
#[allow(clippy::cast_precision_loss)] // A percentage for reading.
fn running_share(count: &Count) -> f64 {
    if count.time_enabled_ns == 0 { 100.0 } else { count.time_running_ns as f64 * 100.0 / count.time_enabled_ns as f64 }
}

#[allow(clippy::cast_precision_loss)] // Seconds and ratios for reading.
pub fn render(report: &StatReport, out: &mut dyn Write) -> std::io::Result<()> {
    let space = if report.kernel { "user and kernel" } else { "user space" };
    let scope = if report.inherit {
        format!("{} at start, each with the threads it creates", threads(report.threads.len()))
    } else {
        format!("{}, without the threads they create", threads(report.threads.len()))
    };
    writeln!(out, "live stat: pid {} ({}), {scope}, {space}", report.pid, report.comm)?;
    writeln!(out, "{:.3} s, stop {}", report.elapsed_ns as f64 / 1e9, report.stop_reason)?;
    let widths: Vec<usize> = report.events.iter().map(|event| event.len().max(15)).collect();
    write!(out, "{:>8}  {:<16}", "tid", "comm")?;
    for (event, width) in report.events.iter().zip(&widths) {
        write!(out, "  {event:>width$}")?;
    }
    writeln!(out)?;
    let row = |out: &mut dyn Write, tid: &str, comm: &str, counts: &[Count]| -> std::io::Result<()> {
        write!(out, "{tid:>8}  {comm:<16}")?;
        for (event, width) in report.events.iter().zip(&widths) {
            write!(out, "  {:>width$}", cell(counts.iter().find(|count| &count.event == event)))?;
        }
        writeln!(out)
    };
    for thread in &report.threads {
        let comm = if thread.exited { format!("{} (exited)", thread.comm) } else { thread.comm.clone() };
        row(out, &thread.tid.to_string(), &comm, &thread.counts)?;
    }
    if report.threads.len() > 1 {
        row(out, "total", "", &report.total)?;
    }
    let find = |name: &str| report.total.iter().find(|count| count.event == name).map(Count::total);
    if let (Some(instructions), Some(cycles)) = (find("instructions"), find("cycles"))
        && cycles > 0
    {
        writeln!(out, "instructions per cycle: {:.3}", instructions as f64 / cycles as f64)?;
    }
    if report.inherit {
        writeln!(
            out,
            "threads created after start: {}, counted in the line of the thread that created them",
            report.threads_created_after_attach
        )?;
    }
    for thread in &report.threads {
        for count in thread.counts.iter().filter(|count| count.multiplexed()) {
            writeln!(
                out,
                "* {} of thread {}: counted {:.1}% of the time it was enabled (multiplexed); the value is scaled",
                count.event,
                thread.tid,
                running_share(count)
            )?;
        }
    }
    for warning in &report.warnings {
        writeln!(out, "warning: {warning}")?;
    }
    Ok(())
}
