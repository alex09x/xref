/*
 * XRef — `live stat` and `stat diff` arguments, and the events they count
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */
use super::super::heap::args::parse_span;
use clap::{Args, Subcommand};
use std::{path::PathBuf, time::Duration};

/// The events `live stat` counts, by the names `perf stat` gives them.
pub const EVENTS: &[(&str, bool)] = &[
    // (name, counted by the PMU)
    ("instructions", true),
    ("cycles", true),
    ("cache-references", true),
    ("cache-misses", true),
    ("branches", true),
    ("branch-misses", true),
    ("page-faults", false),
    ("minor-faults", false),
    ("major-faults", false),
    ("task-clock", false),
    ("context-switches", false),
    ("cpu-migrations", false),
];

/// Events that happen in the kernel: counted only with `--kernel`.
const KERNEL_ONLY: &[&str] = &["context-switches", "cpu-migrations"];

/// The most threads given with `--tid`.
pub const MAX_TIDS: usize = 256;

#[derive(Clone, Debug, Args)]
pub struct StatArgs {
    /// Target process: every thread it has when counting starts, each with the threads it creates
    /// afterwards (as `perf stat -p`).
    #[arg(long)]
    pub pid: Option<u32>,
    /// Count only this thread, without the threads it creates (repeatable; as `perf stat -t TID
    /// --no-inherit`).
    #[arg(long = "tid", value_name = "TID")]
    pub tids: Vec<u32>,
    /// Events, comma-separated: instructions, cycles, cache-references, cache-misses, branches,
    /// branch-misses, page-faults, minor-faults, major-faults, task-clock, context-switches,
    /// cpu-migrations.
    #[arg(long, short = 'e', value_delimiter = ',', default_value = "instructions,cycles")]
    pub events: Vec<String>,
    /// How long to count, e.g. 20m or 500ms; without it, until the process (or every --tid thread)
    /// exits or Ctrl-C.
    #[arg(long, value_parser = parse_span)]
    pub duration: Option<Duration>,
    /// Count in the kernel too (needs `perf_event_paranoid` <= 1 or `CAP_PERFMON`); by default only
    /// user space is counted, as `perf stat -e instructions:u`.
    #[arg(long)]
    pub kernel: bool,
    /// Print the totals as JSON, with the enabled and running time of each counter; `xref stat diff`
    /// reads it.
    #[arg(long)]
    pub json: bool,
    /// Also write the JSON to this new file.
    #[arg(long)]
    pub out: Option<PathBuf>,
}

impl StatArgs {
    /// The process: `--pid`, or 0 when only `--tid` is given (its process is read from /proc).
    pub const fn pid(&self) -> u32 {
        match self.pid {
            Some(pid) => pid,
            None => 0,
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.pid.is_none() && self.tids.is_empty() {
            return Err("live stat needs --pid or --tid".to_owned());
        }
        if self.pid == Some(0) || self.tids.contains(&0) {
            return Err("invalid process or thread ID 0".to_owned());
        }
        if self.tids.len() > MAX_TIDS {
            return Err(format!("at most {MAX_TIDS} --tid threads"));
        }
        if self.duration.is_some_and(|span| span.is_zero() || span > Duration::from_secs(24 * 3600)) {
            return Err("--duration must be 1ms..=24h".to_owned());
        }
        validate_events(&self.events, self.kernel)
    }
}

/// Every event is known, named once, and counted where it happens.
pub fn validate_events(events: &[String], kernel: bool) -> Result<(), String> {
    if events.is_empty() || events.len() > EVENTS.len() {
        return Err(format!("--events takes 1..={} events", EVENTS.len()));
    }
    for (index, event) in events.iter().enumerate() {
        if !EVENTS.iter().any(|(name, _)| name == event) {
            let names: Vec<&str> = EVENTS.iter().map(|(name, _)| *name).collect();
            return Err(format!("unknown event {event:?}; known: {}", names.join(", ")));
        }
        if events[..index].contains(event) {
            return Err(format!("event {event:?} is given twice"));
        }
        if !kernel && KERNEL_ONLY.contains(&event.as_str()) {
            return Err(format!("{event} happen in the kernel: count them with --kernel"));
        }
    }
    Ok(())
}

#[derive(Clone, Debug, Args)]
pub struct StatCommand {
    #[command(subcommand)]
    pub command: StatSubcommand,
}

#[derive(Clone, Debug, Subcommand)]
pub enum StatSubcommand {
    /// Compare `live stat --json` runs: the change of each counter between two runs, or between the
    /// means of two sides with the spread of each (`A1 A2 -- B1 B2`).
    Diff(StatDiffArgs),
}

#[derive(Clone, Debug, Args)]
pub struct StatDiffArgs {
    /// Two runs (A B), or the runs of side A when side B follows `--`.
    #[arg(required = true, value_name = "RUN")]
    pub runs: Vec<PathBuf>,
    /// The runs of side B.
    #[arg(last = true, value_name = "B_RUN")]
    pub other: Vec<PathBuf>,
    /// Print the comparison as JSON.
    #[arg(long)]
    pub json: bool,
}

impl StatDiffArgs {
    /// The runs of each side.
    pub fn sides(&self) -> Result<(&[PathBuf], &[PathBuf]), String> {
        if self.other.is_empty() {
            return match self.runs.as_slice() {
                [a, b] => Ok((std::slice::from_ref(a), std::slice::from_ref(b))),
                _ => Err("give two runs (A B), or the runs of each side as A1 A2 -- B1 B2".to_owned()),
            };
        }
        Ok((&self.runs, &self.other))
    }
}
