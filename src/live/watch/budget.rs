/*
 * XRef — `xref live watch` sampler budget: how many perf hardware watchpoints one session opens
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! `xref live watch` opens one perf hardware breakpoint per watched slot per thread, and each one
//! holds an open file and a 36 KiB ring. The session cap follows the open-file limit: never below
//! the fixed 256 of earlier releases, never above 4096, and the soft `RLIMIT_NOFILE` is raised
//! towards the hard limit when the target's threads need more than it allows.

/// Samplers a session may always open (the fixed cap before #241).
pub const WATCH_SAMPLER_FLOOR: usize = 256;
/// Most samplers one session opens, whatever the open-file limit (4096 rings of 36 KiB).
pub const WATCH_SAMPLER_CEILING: usize = 4096;
/// Open files left for everything else xref holds (the ELF, `/proc` files, `--arm-at` counters).
pub const FD_RESERVE: usize = 64;

/// The open-file limit and the files already open, read before the attach.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FdLimit {
    pub soft: u64,
    pub hard: u64,
    pub open: usize,
}

/// Session cap under `limit`.
#[must_use]
pub fn sampler_cap(limit: FdLimit) -> usize {
    let soft = usize::try_from(limit.soft).unwrap_or(usize::MAX);
    soft.saturating_sub(limit.open).saturating_sub(FD_RESERVE).clamp(WATCH_SAMPLER_FLOOR, WATCH_SAMPLER_CEILING)
}

/// Soft limit to ask for so that `required` samplers fit, with room up to the ceiling for threads
/// the target starts later; `None` when the current limit already fits them or raising cannot help.
#[must_use]
pub fn wanted_soft_limit(required: usize, limit: FdLimit) -> Option<u64> {
    if required <= sampler_cap(limit) || required > WATCH_SAMPLER_CEILING {
        return None;
    }
    let want = WATCH_SAMPLER_CEILING.saturating_add(limit.open).saturating_add(FD_RESERVE);
    let want = u64::try_from(want).unwrap_or(u64::MAX).min(limit.hard);
    (want > limit.soft).then_some(want)
}

/// The refusal when `slots * threads` samplers exceed `cap`; it says what to change.
#[must_use]
pub fn sampler_cap_error(pid: u32, slots: usize, threads: usize, cap: usize, limit: FdLimit) -> String {
    let required = slots.saturating_mul(threads);
    let head = format!(
        "target process {pid} requires {required} hardware watchpoint samplers ({slots} slots * {threads} threads), exceeding session cap {cap}"
    );
    if required > WATCH_SAMPLER_CEILING {
        return format!(
            "{head}, the most one session opens; watch fewer addresses at once (each <ADDR> and --follow slot takes one sampler per thread)"
        );
    }
    let need = required.saturating_add(limit.open).saturating_add(FD_RESERVE);
    format!(
        "{head}: each sampler is one open file and the open-file limit is {} (hard {}); raise it to at least {need} (`ulimit -n {need}` in the shell that runs xref; above the hard limit only root can) and rerun",
        limit.soft, limit.hard
    )
}

#[cfg(target_os = "linux")]
fn read_fd_limit() -> FdLimit {
    use rustix::process::{Resource, getrlimit};

    let lim = getrlimit(Resource::Nofile);
    let open = std::fs::read_dir("/proc/self/fd").map_or(0, Iterator::count);
    FdLimit { soft: lim.current.unwrap_or(u64::MAX), hard: lim.maximum.unwrap_or(u64::MAX), open }
}

/// Returns the session cap for `slots` watchpoints on `threads` threads, first raising the soft
/// open-file limit when that lets them fit. Refuses before anything is attached otherwise.
#[cfg(target_os = "linux")]
pub fn reserve_watch_samplers(pid: u32, slots: usize, threads: usize) -> Result<usize, String> {
    use rustix::process::{Resource, Rlimit, setrlimit};

    let required = slots.saturating_mul(threads);
    let mut limit = read_fd_limit();
    if let Some(soft) = wanted_soft_limit(required, limit) {
        let maximum = (limit.hard != u64::MAX).then_some(limit.hard);
        if setrlimit(Resource::Nofile, Rlimit { current: Some(soft), maximum }).is_ok() {
            limit.soft = soft;
        }
    }
    let cap = sampler_cap(limit);
    if required > cap {
        return Err(sampler_cap_error(pid, slots, threads, cap, limit));
    }
    Ok(cap)
}

/// `--arm-at` check: refuse before waiting for the arm address, not after it ran, when the target's
/// current threads already need more samplers than the session may open.
#[cfg(target_os = "linux")]
pub fn check_before_arm(pid: u32, slots: usize) -> Result<(), String> {
    let task_dir = std::path::Path::new("/proc").join(pid.to_string()).join("task");
    let threads = crate::live::probe::tracefs::read_tid_set(&task_dir)?.len();
    reserve_watch_samplers(pid, slots, threads).map(drop)
}

#[cfg(not(target_os = "linux"))]
pub const fn check_before_arm(_pid: u32, _slots: usize) -> Result<(), String> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn limit(soft: u64, hard: u64, open: usize) -> FdLimit {
        FdLimit { soft, hard, open }
    }

    #[test]
    fn cap_follows_the_open_file_limit_between_floor_and_ceiling() {
        // The usual soft limit: 1024 - 10 open - 64 reserve.
        assert_eq!(sampler_cap(limit(1024, 1024, 10)), 950);
        // A tight limit never drops below the earlier fixed cap.
        assert_eq!(sampler_cap(limit(128, 128, 10)), WATCH_SAMPLER_FLOOR);
        // An unlimited one stops at the ceiling.
        assert_eq!(sampler_cap(limit(u64::MAX, u64::MAX, 10)), WATCH_SAMPLER_CEILING);
    }

    #[test]
    fn four_slots_on_93_threads_fit_the_default_limit_and_few_threads_are_unchanged() {
        let default = limit(1024, 524_288, 12);
        assert!(4 * 93 <= sampler_cap(default));
        assert_eq!(wanted_soft_limit(4 * 93, default), None);
        // What fitted the fixed 256 still fits without touching the limit.
        assert_eq!(wanted_soft_limit(256, limit(300, 300, 12)), None);
        assert!(256 <= sampler_cap(limit(300, 300, 12)));
    }

    #[test]
    fn soft_limit_is_raised_towards_the_hard_one_only_when_needed() {
        // 4 slots * 300 threads on soft 1024: ask for the ceiling plus headroom, under the hard limit.
        assert_eq!(wanted_soft_limit(1200, limit(1024, 524_288, 12)), Some(4096 + 12 + 64));
        assert_eq!(wanted_soft_limit(1200, limit(1024, 2048, 12)), Some(2048));
        // Hard limit already reached, or more than any session opens: nothing to ask for.
        assert_eq!(wanted_soft_limit(1200, limit(1024, 1024, 12)), None);
        assert_eq!(wanted_soft_limit(5000, limit(1024, 524_288, 12)), None);
    }

    #[test]
    fn refusal_names_the_limit_to_raise_or_the_ceiling() {
        let msg = sampler_cap_error(42, 4, 300, 950, limit(1024, 1024, 10));
        assert!(msg.starts_with(
            "target process 42 requires 1200 hardware watchpoint samplers (4 slots * 300 threads), exceeding session cap 950"
        ));
        assert!(msg.contains("open-file limit is 1024 (hard 1024)"), "{msg}");
        assert!(msg.contains("raise it to at least 1274 (`ulimit -n 1274`"), "{msg}");

        let msg = sampler_cap_error(42, 4, 2000, WATCH_SAMPLER_CEILING, limit(u64::MAX, u64::MAX, 10));
        assert!(msg.contains("exceeding session cap 4096, the most one session opens"), "{msg}");
        assert!(!msg.contains("ulimit"), "{msg}");
    }
}
