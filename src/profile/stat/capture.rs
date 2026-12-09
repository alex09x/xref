/*
 * XRef — `live stat` counting: one perf counter per thread and event, read once at the end
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */
use super::report::{Count, OPERATION, StatReport, ThreadCounts};
use crate::live::types::{SCHEMA_VERSION, TOOL_NAME, TOOL_VERSION};
use perf_event::events::{Hardware, Software};
use perf_event::{Builder, Counter};
use std::collections::BTreeSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// How often the process is checked for exit and new threads.
const POLL: Duration = Duration::from_millis(10);

pub struct Settings<'a> {
    pub pid: Option<u32>,
    pub tids: &'a [u32],
    pub events: &'a [String],
    pub kernel: bool,
    pub duration: Option<Duration>,
    pub cancel: Option<&'a AtomicBool>,
}

struct Thread {
    tid: u32,
    comm: String,
    counters: Vec<(String, Counter)>,
}

fn builder(event: &str) -> Builder<'static> {
    match event {
        "instructions" => Builder::new(Hardware::INSTRUCTIONS),
        "cycles" => Builder::new(Hardware::CPU_CYCLES),
        "cache-references" => Builder::new(Hardware::CACHE_REFERENCES),
        "cache-misses" => Builder::new(Hardware::CACHE_MISSES),
        "branches" => Builder::new(Hardware::BRANCH_INSTRUCTIONS),
        "branch-misses" => Builder::new(Hardware::BRANCH_MISSES),
        "page-faults" => Builder::new(Software::PAGE_FAULTS),
        "minor-faults" => Builder::new(Software::PAGE_FAULTS_MIN),
        "major-faults" => Builder::new(Software::PAGE_FAULTS_MAJ),
        "task-clock" => Builder::new(Software::TASK_CLOCK),
        "context-switches" => Builder::new(Software::CONTEXT_SWITCHES),
        _ => Builder::new(Software::CPU_MIGRATIONS),
    }
}

fn open_error(event: &str, tid: u32, error: &std::io::Error) -> String {
    let paranoid = std::fs::read_to_string("/proc/sys/kernel/perf_event_paranoid")
        .map_or_else(|_| "unknown".to_owned(), |text| text.trim().to_owned());
    match error.raw_os_error() {
        Some(libc::EACCES | libc::EPERM) => format!(
            "permission_denied: perf_event_open {event} for thread {tid} ({error}; perf_event_paranoid={paranoid}): \
             counting user space of your own process needs perf_event_paranoid <= 2, --kernel needs <= 1, \
             another user's process CAP_PERFMON"
        ),
        Some(libc::ENOENT | libc::EOPNOTSUPP | libc::ENODEV) => {
            format!("counter_unavailable: {event} cannot be counted on this machine ({error}; a VM may hide the PMU)")
        }
        _ => format!("perf_event_open {event} for thread {tid}: {error}"),
    }
}

/// The task's state letter from `/proc/<pid>/task/<tid>/stat`; `None` once it is gone.
fn state(pid: u32, tid: u32) -> Option<char> {
    let text = std::fs::read_to_string(format!("/proc/{pid}/task/{tid}/stat")).ok()?;
    text.rsplit_once(") ").and_then(|(_, rest)| rest.chars().next())
}

fn running(pid: u32, tid: u32) -> bool {
    !matches!(state(pid, tid), None | Some('Z' | 'X' | 'x'))
}

fn comm(pid: u32, tid: u32) -> String {
    std::fs::read_to_string(format!("/proc/{pid}/task/{tid}/comm"))
        .map(|name| name.trim().to_owned())
        .unwrap_or_default()
}

fn tasks(pid: u32) -> Result<BTreeSet<u32>, String> {
    let dir = std::fs::read_dir(format!("/proc/{pid}/task")).map_err(|error| format!("process {pid}: {error}"))?;
    Ok(dir.filter_map(|entry| entry.ok()?.file_name().to_str()?.parse().ok()).collect())
}

/// The process a thread belongs to (`Tgid` in its status).
fn process_of(tid: u32) -> Result<u32, String> {
    let status =
        std::fs::read_to_string(format!("/proc/{tid}/status")).map_err(|error| format!("thread {tid}: {error}"))?;
    status
        .lines()
        .find_map(|line| line.strip_prefix("Tgid:"))
        .and_then(|value| value.trim().parse().ok())
        .ok_or_else(|| format!("thread {tid}: no Tgid in its status"))
}

/// The process and the threads to count, and whether their counters inherit.
fn targets(settings: &Settings<'_>) -> Result<(u32, Vec<u32>, bool), String> {
    if settings.tids.is_empty() {
        let pid = settings.pid.ok_or("live stat needs --pid or --tid")?;
        let threads: Vec<u32> = tasks(pid)?.into_iter().filter(|&tid| running(pid, tid)).collect();
        return Ok((pid, threads, true));
    }
    let pid = process_of(settings.tids[0])?;
    for &tid in settings.tids {
        let owner = process_of(tid)?;
        if owner != pid || settings.pid.is_some_and(|given| given != owner) {
            return Err(format!(
                "thread {tid} belongs to process {owner}: every --tid must be a thread of one process"
            ));
        }
    }
    let mut tids = settings.tids.to_vec();
    tids.sort_unstable();
    tids.dedup();
    Ok((pid, tids, false))
}

fn open(pid: u32, tid: u32, settings: &Settings<'_>, inherit: bool) -> Result<Thread, String> {
    let observed = i32::try_from(tid).map_err(|_| "TID exceeds pid_t")?;
    let mut counters = Vec::with_capacity(settings.events.len());
    for event in settings.events {
        let mut builder = builder(event);
        builder.observe_pid(observed).any_cpu().inherit(inherit).exclude_kernel(!settings.kernel).exclude_hv(true);
        let counter = builder.build().map_err(|error| open_error(event, tid, &error))?;
        counters.push((event.clone(), counter));
    }
    Ok(Thread { tid, comm: comm(pid, tid), counters })
}

fn read(counter: &mut Counter, event: &str) -> Result<Count, String> {
    let data = counter.read_full().map_err(|error| format!("reading {event}: {error}"))?;
    let enabled = data.time_enabled().unwrap_or_default();
    let running = data.time_running().unwrap_or_default();
    let nanos = |span: Duration| u64::try_from(span.as_nanos()).unwrap_or(u64::MAX);
    let value = data.count();
    let estimate = (running < enabled && !running.is_zero())
        .then(|| u64::try_from(u128::from(value) * enabled.as_nanos() / running.as_nanos()).unwrap_or(u64::MAX));
    Ok(Count {
        event: event.to_owned(),
        value,
        time_enabled_ns: nanos(enabled),
        time_running_ns: nanos(running),
        estimate,
    })
}

/// Counts until the duration ends, the process (or every --tid thread) exits, or `cancel` is set.
pub fn count(settings: &Settings<'_>) -> Result<StatReport, String> {
    let (pid, tids, inherit) = targets(settings)?;
    let mut threads = Vec::with_capacity(tids.len());
    let mut warnings = Vec::new();
    for &tid in &tids {
        match open(pid, tid, settings, inherit) {
            Ok(thread) => threads.push(thread),
            // A thread that ended while counting was set up.
            Err(_) if !running(pid, tid) => warnings.push(format!("thread {tid} exited before counting started")),
            Err(error) => return Err(error),
        }
    }
    if threads.is_empty() {
        return Err(format!("no thread of process {pid} could be counted"));
    }
    for thread in &mut threads {
        for (event, counter) in &mut thread.counters {
            counter.enable().map_err(|error| format!("enabling {event}: {error}"))?;
        }
    }
    let started = Instant::now();
    eprintln!("xref: counting {} of pid {pid}: {}", super::report::threads(threads.len()), settings.events.join(","));
    let mut seen: BTreeSet<u32> = tasks(pid).unwrap_or_default();
    let initial = seen.clone();
    let counted: Vec<u32> = threads.iter().map(|thread| thread.tid).collect();
    let stop_reason = loop {
        let left = settings.duration.map(|span| span.saturating_sub(started.elapsed()));
        if left.is_some_and(|left| left.is_zero()) {
            break "duration";
        }
        std::thread::sleep(left.map_or(POLL, |left| left.min(POLL)));
        if settings.cancel.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
            break "cancelled";
        }
        if inherit {
            // Gone, or a zombie whose threads have all ended.
            let live = tasks(pid).unwrap_or_default();
            if live.iter().all(|&tid| !running(pid, tid)) {
                break "process_exited";
            }
            seen.extend(live);
        } else if counted.iter().all(|&tid| !running(pid, tid)) {
            break "threads_exited";
        }
    };
    let elapsed = started.elapsed();
    let mut report = StatReport {
        schema_version: SCHEMA_VERSION,
        tool: TOOL_NAME.to_owned(),
        tool_version: TOOL_VERSION.to_owned(),
        operation: OPERATION.to_owned(),
        pid,
        comm: comm(pid, pid),
        scope: if inherit { "process" } else { "threads" }.to_owned(),
        inherit,
        kernel: settings.kernel,
        events: settings.events.to_vec(),
        elapsed_ns: u64::try_from(elapsed.as_nanos()).unwrap_or(u64::MAX),
        stop_reason: stop_reason.to_owned(),
        threads_created_after_attach: seen.difference(&initial).count(),
        warnings,
        ..StatReport::default()
    };
    for thread in &mut threads {
        // Stopped first, so every counter covers the same span; an exited thread keeps its count.
        for (_, counter) in &mut thread.counters {
            let _ = counter.disable();
        }
    }
    for thread in &mut threads {
        let counts =
            thread.counters.iter_mut().map(|(event, counter)| read(counter, event)).collect::<Result<_, _>>()?;
        report.threads.push(ThreadCounts {
            tid: thread.tid,
            comm: std::mem::take(&mut thread.comm),
            exited: !running(pid, thread.tid),
            counts,
        });
    }
    report.sum();
    Ok(report)
}
