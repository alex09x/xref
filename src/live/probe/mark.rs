/*
 * XRef — Stage L2 mark-file tailer and regular-expression matcher
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::PathBuf;

pub use crate::simple_regex::SimpleRegex;

pub fn validate_regex(pattern: &str) -> Result<(), String> {
    SimpleRegex::compile(pattern).map(|_| ())
}

const MAX_MARK_READ_PER_UPDATE: usize = 1024 * 1024;
const MAX_MARK_LINE: usize = 64 * 1024;

/// A mark file must be a regular file (it may not exist yet); devices and FIFOs never reach EOF.
pub fn validate_mark_file(path: &std::path::Path) -> Result<(), String> {
    match std::fs::metadata(path) {
        Ok(meta) if !meta.is_file() => Err(format!("--mark-file {} is not a regular file", path.display())),
        _ => Ok(()),
    }
}

/// `CLOCK_MONOTONIC` in nanoseconds — the clock tracefs uses with `trace_clock=mono`.
#[cfg(target_os = "linux")]
fn monotonic_now_ns() -> u64 {
    let now = rustix::time::clock_gettime(rustix::time::ClockId::Monotonic);
    u64::try_from(now.tv_sec)
        .unwrap_or(0)
        .saturating_mul(1_000_000_000)
        .saturating_add(u64::try_from(now.tv_nsec).unwrap_or(0))
}

#[cfg(not(target_os = "linux"))]
fn monotonic_now_ns() -> u64 {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    u64::try_from(START.get_or_init(std::time::Instant::now).elapsed().as_nanos()).unwrap_or(u64::MAX)
}

/// Marks kept with their observation time, so hits are matched to the mark current at the hit.
const MAX_MARK_HISTORY: usize = 1024;

pub struct MarkTracker {
    path: PathBuf,
    regex: SimpleRegex,
    file: Option<File>,
    offset: u64,
    partial: Vec<u8>,
    latest_mark: Option<String>,
    skip_partial_line: bool,
    /// (`CLOCK_MONOTONIC` ns when the line was read, line); lines present at start are at 0.
    history: std::collections::VecDeque<(u64, String)>,
    /// The newest entry dropped from `history`, with its observation time.
    evicted: Option<(u64, String)>,
    started: bool,
}

impl MarkTracker {
    pub fn new(path: PathBuf, pattern: &str) -> Result<Self, String> {
        let regex = SimpleRegex::compile(pattern)?;
        let mut tracker = Self {
            path,
            regex,
            file: None,
            offset: 0,
            partial: Vec::new(),
            latest_mark: None,
            skip_partial_line: false,
            history: std::collections::VecDeque::new(),
            evicted: None,
            started: false,
        };
        tracker.update();
        tracker.started = true;
        Ok(tracker)
    }

    /// Read new lines now. The probe loop calls this every iteration (about every 5 ms), so each
    /// line's observation time is within one poll of when it was written.
    pub fn poll(&mut self) {
        self.update();
    }

    /// The latest mark observed at or before `timestamp_ns` (`CLOCK_MONOTONIC`, as tracefs reports
    /// with `trace_clock=mono`); a line read after the hit is never attached to it.
    #[must_use]
    pub fn mark_at(&self, timestamp_ns: u64) -> Option<&str> {
        self.history
            .iter()
            .rev()
            .chain(self.evicted.iter())
            .find(|(observed, _)| *observed <= timestamp_ns)
            .map(|(_, line)| line.as_str())
    }

    fn record(&mut self, line: String) {
        let observed = if self.started { monotonic_now_ns() } else { 0 };
        if self.history.len() >= MAX_MARK_HISTORY {
            self.evicted = self.history.pop_front();
        }
        self.latest_mark = Some(line.clone());
        self.history.push_back((observed, line));
    }

    /// Reopen from the start when PATH was rotated (new inode) or truncated in place
    /// (`copytruncate`: shorter than what was read); the previous mark stays until a new one.
    #[cfg(unix)]
    fn follow_rotation(&mut self) {
        use std::os::unix::fs::MetadataExt;
        let (Some(file), Ok(current)) = (&self.file, std::fs::metadata(&self.path)) else { return };
        let Ok(open) = file.metadata() else { return };
        if (open.dev(), open.ino()) != (current.dev(), current.ino()) || current.len() < self.offset {
            self.file = None;
            self.offset = 0;
            self.partial.clear();
            self.skip_partial_line = false;
        }
    }

    // Live probing is not exposed on Windows. Keep the platform-neutral tracker tests buildable;
    // creation time distinguishes replacement files in the test fixture.
    #[cfg(windows)]
    fn follow_rotation(&mut self) {
        let (Some(file), Ok(current)) = (&self.file, std::fs::metadata(&self.path)) else { return };
        let Ok(open) = file.metadata() else { return };
        if open.created().ok() != current.created().ok() || current.len() < self.offset {
            self.file = None;
            self.offset = 0;
            self.partial.clear();
            self.skip_partial_line = false;
        }
    }

    pub fn update(&mut self) {
        self.follow_rotation();
        if self.file.is_none()
            && let Ok(mut f) = File::open(&self.path)
        {
            // Start from the file's last megabyte so a large existing log yields its current mark
            // at once; the first (possibly cut) line of that tail is skipped.
            let len = f.metadata().map_or(0, |meta| meta.len());
            let tail = u64::try_from(MAX_MARK_READ_PER_UPDATE).unwrap_or(u64::MAX);
            if self.offset == 0 && len > tail {
                self.offset = len - tail;
                self.skip_partial_line = true;
            }
            let _ = f.seek(SeekFrom::Start(self.offset));
            self.file = Some(f);
        }
        let Some(ref mut file) = self.file else { return };
        let mut buf = [0_u8; 4096];
        // Bound the work per call so a fast writer cannot stall the probe loop; the remainder is
        // read on the next hit or poll. Overlong lines keep only their first MAX_MARK_LINE bytes.
        let mut budget = MAX_MARK_READ_PER_UPDATE;
        let mut found = Vec::new();
        while budget > 0 {
            match file.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    budget = budget.saturating_sub(n);
                    let n_u64 = u64::try_from(n).unwrap_or(0);
                    self.offset = self.offset.saturating_add(n_u64);
                    for &byte in &buf[..n] {
                        if byte == b'\n' && std::mem::take(&mut self.skip_partial_line) {
                            self.partial.clear();
                        } else if byte == b'\n' {
                            let matched = std::str::from_utf8(&self.partial)
                                .ok()
                                .map(|line| line.trim_end_matches('\r'))
                                .filter(|line| self.regex.is_match(line))
                                .map(str::to_owned);
                            if let Some(line) = matched {
                                found.push(line);
                            }
                            self.partial.clear();
                        } else if self.partial.len() < MAX_MARK_LINE {
                            self.partial.push(byte);
                        } else {
                            // An overlong line is never matched on its prefix; it is skipped whole.
                            self.skip_partial_line = true;
                        }
                    }
                }
            }
        }
        for line in found {
            self.record(line);
        }
    }

    /// Latest mark in the file now (tests); probe output uses the time-aligned `mark_at`.
    #[cfg(test)]
    #[must_use]
    pub fn current_mark(&mut self) -> Option<&str> {
        self.update();
        self.latest_mark.as_deref()
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::unreadable_literal)]
#[path = "mark_tests.rs"]
mod tests;
