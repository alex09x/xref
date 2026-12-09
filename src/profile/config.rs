/*
 * XRef — bounded sampling profile configuration
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */
use clap::ValueEnum;
use serde::Serialize;
use std::time::Duration;

pub const MAX_DURATION_MS: u64 = 7 * 24 * 60 * 60 * 1000;
pub const MAX_THREADS: usize = 256;
pub const MAX_SAMPLES: u64 = 50_000_000;
pub const MAX_STACK_BYTES: u32 = 65_528;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, ValueEnum)]
#[serde(rename_all = "snake_case")]
pub enum Event {
    #[default]
    Cycles,
    Instructions,
    CacheMisses,
    BranchMisses,
}

impl Event {
    #[cfg(any(test, all(target_os = "linux", target_arch = "x86_64")))]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Cycles => "cycles",
            Self::Instructions => "instructions",
            Self::CacheMisses => "cache-misses",
            Self::BranchMisses => "branch-misses",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, ValueEnum)]
#[serde(rename_all = "snake_case")]
pub enum Callers {
    #[default]
    Dwarf,
    Lbr,
    Fp,
    None,
}

impl Callers {
    #[cfg(any(test, all(target_os = "linux", target_arch = "x86_64")))]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Dwarf => "dwarf",
            Self::Lbr => "lbr",
            Self::Fp => "fp",
            Self::None => "none",
        }
    }
}

#[cfg_attr(not(any(test, all(target_os = "linux", target_arch = "x86_64"))), allow(dead_code))]
#[derive(Clone, Debug)]
pub struct Config {
    pub event: Event,
    /// Further events sampled in the same session, each by its own sampler per thread.
    pub extra_events: Vec<Event>,
    pub frequency_hz: Option<u64>,
    pub period: Option<u64>,
    pub duration: Duration,
    pub max_samples: u64,
    pub stack_bytes: u32,
    pub tids: Vec<u32>,
    pub include_kernel: bool,
    pub callers: Callers,
    pub trigger_probe: Option<u64>,
    pub trigger_window: Duration,
    pub max_windows: Option<usize>,
    pub trigger_fetch: Vec<String>,
    pub trigger_filter: Vec<String>,
    /// Processes sampled beyond the target: forked children, name or command-line matches.
    pub follow: Follow,
}

/// How processes beyond the first target are selected.
#[cfg_attr(not(any(test, all(target_os = "linux", target_arch = "x86_64"))), allow(dead_code))]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Follow {
    pub children: bool,
    /// Exact process name (`/proc/PID/comm`, at most 15 bytes as the kernel keeps it).
    pub comm: Option<String>,
    /// Substring of the command line (arguments joined by spaces).
    pub argv: Option<String>,
}

#[cfg_attr(not(any(test, all(target_os = "linux", target_arch = "x86_64"))), allow(dead_code))]
impl Follow {
    pub const fn any(&self) -> bool {
        self.children || self.comm.is_some() || self.argv.is_some()
    }

    /// Whether a process name (raw bytes) and command line select a process.
    pub fn matches(&self, comm: &[u8], argv: &str) -> bool {
        let by_comm = self.comm.as_deref().is_some_and(|want| comm == truncate_comm(want));
        let by_argv = self.argv.as_deref().is_some_and(|want| argv.contains(want));
        by_comm || by_argv
    }
}

/// The kernel keeps the first 15 bytes of a process name, even mid-character.
#[cfg_attr(not(any(test, all(target_os = "linux", target_arch = "x86_64"))), allow(dead_code))]
pub fn truncate_comm(name: &str) -> &[u8] {
    let bytes = name.as_bytes();
    &bytes[..bytes.len().min(15)]
}

impl Default for Config {
    fn default() -> Self {
        Self {
            event: Event::Cycles,
            extra_events: Vec::new(),
            frequency_hz: Some(4000),
            period: None,
            duration: Duration::from_secs(10),
            max_samples: 10_000_000,
            stack_bytes: 2048,
            tids: Vec::new(),
            include_kernel: false,
            callers: Callers::Dwarf,
            trigger_probe: None,
            trigger_window: Duration::from_millis(200),
            max_windows: None,
            trigger_fetch: Vec::new(),
            trigger_filter: Vec::new(),
            follow: Follow::default(),
        }
    }
}

impl Config {
    pub fn validate(&self) -> Result<(), String> {
        if self.extra_events.len() > 3
            || self.extra_events.contains(&self.event)
            || self.extra_events.iter().enumerate().any(|(index, event)| self.extra_events[..index].contains(event))
        {
            return Err("--event takes up to four different events".to_owned());
        }
        if self.duration.is_zero() || self.duration > Duration::from_millis(MAX_DURATION_MS) {
            return Err(format!("profile duration must be in 1..={MAX_DURATION_MS} ms"));
        }
        match (self.frequency_hz, self.period) {
            (Some(1..=100_000), None) | (None, Some(1..)) => {}
            _ => return Err("profile requires exactly one positive --freq (at most 100000) or --period".to_owned()),
        }
        if !(1..=MAX_SAMPLES).contains(&self.max_samples) {
            return Err(format!("profile max samples must be in 1..={MAX_SAMPLES}"));
        }
        if self.stack_bytes == 0 || self.stack_bytes > MAX_STACK_BYTES || !self.stack_bytes.is_multiple_of(8) {
            return Err(format!("profile stack bytes must be an 8-byte multiple in 8..={MAX_STACK_BYTES}"));
        }
        if self.tids.len() > MAX_THREADS || self.tids.contains(&0) {
            return Err(format!("profile TIDs must be non-zero and at most {MAX_THREADS} entries"));
        }
        if self.trigger_probe.is_some() && (self.trigger_window.is_zero() || self.trigger_window > self.duration) {
            return Err("trigger window must be positive and no longer than the profile duration".to_owned());
        }
        if self.max_windows.is_some_and(|count| count == 0 || count > 10_000 || self.trigger_probe.is_none()) {
            return Err("max windows requires a trigger and must be between 1 and 10000".to_owned());
        }
        if self.trigger_probe.is_some() && !self.extra_events.is_empty() {
            return Err("a trigger probe samples one --event".to_owned());
        }
        if self.trigger_probe.is_none() && (!self.trigger_fetch.is_empty() || !self.trigger_filter.is_empty()) {
            return Err("trigger fetches and filters require a trigger probe".to_owned());
        }
        #[cfg(any(target_os = "linux", test))]
        {
            let fetches = crate::live::parse_profile_fetches(&self.trigger_fetch)?;
            let names = fetches.iter().map(|fetch| fetch.name.clone()).collect::<Vec<_>>();
            crate::live::parse_profile_filters(&self.trigger_filter, false, &names)?;
        }
        if self.follow.any() && (!self.tids.is_empty() || self.trigger_probe.is_some()) {
            return Err(
                "--follow-children, --comm and --argv-match cannot be combined with --tid or a trigger".to_owned()
            );
        }
        if self.follow.comm.as_deref().is_some_and(str::is_empty)
            || self.follow.argv.as_deref().is_some_and(str::is_empty)
        {
            return Err("--comm and --argv-match need a non-empty pattern".to_owned());
        }
        let unique: std::collections::BTreeSet<_> = self.tids.iter().collect();
        if unique.len() != self.tids.len() {
            return Err("profile TIDs must be distinct".to_owned());
        }
        Ok(())
    }
}

pub fn parse_duration(text: &str) -> Result<Duration, String> {
    let (number, multiplier) = if let Some(value) = text.strip_suffix("ms") {
        (value, 1)
    } else if let Some(value) = text.strip_suffix('s') {
        (value, 1000)
    } else {
        return Err("duration must have ms or s suffix".to_owned());
    };
    let milliseconds =
        number.parse::<u64>().map_err(|_| "invalid duration")?.checked_mul(multiplier).ok_or("duration overflow")?;
    if !(1..=MAX_DURATION_MS).contains(&milliseconds) {
        return Err("duration out of range".to_owned());
    }
    Ok(Duration::from_millis(milliseconds))
}
