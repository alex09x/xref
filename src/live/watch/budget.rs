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
    /// Descriptors numbered under `soft`: these take room a new file could get.
    pub open: usize,
    /// Every open descriptor, also those numbered above `soft`. A new limit is computed from this,
    /// so descriptors that a higher limit brings under it are already counted.
    pub open_total: usize,
}

/// Samplers the soft limit leaves room for, before the floor and the ceiling apply.
#[must_use]
pub fn fd_budget(limit: FdLimit) -> usize {
    let soft = usize::try_from(limit.soft).unwrap_or(usize::MAX);
    soft.saturating_sub(limit.open).saturating_sub(FD_RESERVE)
}

/// Session cap under `limit`.
#[must_use]
pub fn sampler_cap(limit: FdLimit) -> usize {
    fd_budget(limit).clamp(WATCH_SAMPLER_FLOOR, WATCH_SAMPLER_CEILING)
}

/// Whether `required` more files fit under the soft limit at all. The floor keeps what fitted the
/// old fixed cap working, but it cannot make files appear: past this, the attach would fail midway.
#[must_use]
pub fn fits_open_files(required: usize, limit: FdLimit) -> bool {
    let wanted = u64::try_from(required.saturating_add(limit.open)).unwrap_or(u64::MAX);
    wanted <= limit.soft
}

/// Soft limit to ask for so that `required` samplers fit, with room up to the ceiling for threads
/// the target starts later; `None` when the current limit already fits them or raising cannot help.
/// Decided on the open-file budget itself, so a soft limit below the floor is raised too.
#[must_use]
pub fn wanted_soft_limit(required: usize, limit: FdLimit) -> Option<u64> {
    if required <= fd_budget(limit) || required > WATCH_SAMPLER_CEILING {
        return None;
    }
    let want = WATCH_SAMPLER_CEILING.saturating_add(limit.open_total).saturating_add(FD_RESERVE);
    let want = u64::try_from(want).unwrap_or(u64::MAX).min(limit.hard);
    (want > limit.soft).then_some(want)
}

/// The refusal when `slots * threads` samplers exceed `cap`; it says what to change.
#[must_use]
pub fn sampler_cap_error(pid: u32, slots: usize, threads: usize, cap: usize, limit: FdLimit) -> String {
    let required = slots.saturating_mul(threads);
    let head = format!(
        "target process {pid} requires {required} hardware watchpoint samplers ({slots} slots * {threads} threads)"
    );
    if required > WATCH_SAMPLER_CEILING {
        return format!(
            "{head}, more than the {WATCH_SAMPLER_CEILING} one session opens; watch fewer addresses at once (each <ADDR> and --follow slot takes one sampler per thread)"
        );
    }
    let need = required.saturating_add(limit.open_total).saturating_add(FD_RESERVE);
    let advice = if u64::try_from(need).unwrap_or(u64::MAX) > limit.hard {
        format!("raise the hard limit to at least {need} (as root: `ulimit -n {need}` in the shell that runs xref)")
    } else {
        format!("raise the soft limit to at least {need} (`ulimit -Sn {need}` in the shell that runs xref)")
    };
    let over_cap = if required > cap { format!(", exceeding session cap {cap}") } else { String::new() };
    format!(
        "{head}{over_cap}: each sampler is one open file and the open-file limit is {} (hard {}); {advice} and rerun",
        limit.soft, limit.hard
    )
}

#[cfg(target_os = "linux")]
fn read_fd_limit() -> Result<FdLimit, String> {
    use rustix::process::{Resource, getrlimit};

    let lim = getrlimit(Resource::Nofile);
    let soft = lim.current.unwrap_or(u64::MAX);
    let numbers = std::fs::read_dir("/proc/self/fd")
        .map_err(|e| format!("cannot count open files in /proc/self/fd for the watchpoint sampler budget: {e}"))?
        .filter_map(|entry| entry.ok()?.file_name().to_str()?.parse::<u64>().ok())
        .collect::<Vec<_>>();
    Ok(FdLimit {
        soft,
        hard: lim.maximum.unwrap_or(u64::MAX),
        open: occupied_below(&numbers, soft),
        open_total: occupied_below(&numbers, u64::MAX),
    })
}

/// Descriptor numbers that take room under the soft limit: a new file gets a number below it, so
/// an inherited descriptor numbered above it does not count. One of `numbers` is the directory
/// handle that listed them, closed again before any sampler opens.
#[must_use]
pub fn occupied_below(numbers: &[u64], soft: u64) -> usize {
    numbers.iter().filter(|&&n| n < soft).count().saturating_sub(1)
}

/// Returns the session cap for `slots` watchpoints on `threads` threads, first raising the soft
/// open-file limit when that lets them fit. Refuses before anything is attached otherwise.
#[cfg(target_os = "linux")]
pub fn reserve_watch_samplers(pid: u32, slots: usize, threads: usize) -> Result<usize, String> {
    use rustix::process::{Resource, Rlimit, setrlimit};

    let required = slots.saturating_mul(threads);
    let mut limit = read_fd_limit()?;
    if let Some(soft) = wanted_soft_limit(required, limit) {
        let maximum = (limit.hard != u64::MAX).then_some(limit.hard);
        if setrlimit(Resource::Nofile, Rlimit { current: Some(soft), maximum }).is_ok() {
            // Descriptors between the old and the new limit now take room too.
            limit = read_fd_limit()?;
        }
    }
    let cap = sampler_cap(limit);
    if required > cap || !fits_open_files(required, limit) {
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
        FdLimit { soft, hard, open, open_total: open }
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
        // A soft limit below the floor is raised too, so 200 samplers do not run out of files.
        assert_eq!(wanted_soft_limit(200, limit(128, 1024, 10)), Some(1024));
        // Hard limit already reached, or more than any session opens: nothing to ask for.
        assert_eq!(wanted_soft_limit(1200, limit(1024, 1024, 12)), None);
        assert_eq!(wanted_soft_limit(5000, limit(1024, 524_288, 12)), None);
    }

    #[test]
    fn refusal_names_the_open_file_limit_to_raise() {
        let msg = sampler_cap_error(42, 4, 300, 950, limit(1024, 1024, 10));
        assert!(msg.starts_with(
            "target process 42 requires 1200 hardware watchpoint samplers (4 slots * 300 threads), exceeding session cap 950"
        ));
        assert!(msg.contains("open-file limit is 1024 (hard 1024)"), "{msg}");
        assert!(msg.contains("raise the hard limit to at least 1274 (as root: `ulimit -n 1274`"), "{msg}");

        // Under the hard limit (raising it in-process failed): only the soft limit, so a plain
        // `ulimit -n` does not lower the shell's hard limit.
        let msg = sampler_cap_error(42, 4, 300, 950, limit(1024, 1_048_576, 10));
        assert!(msg.contains("raise the soft limit to at least 1274 (`ulimit -Sn 1274`"), "{msg}");

        // Within the cap (its floor) but more files than the limit has: refused without claiming
        // the cap was exceeded.
        let tight = limit(128, 128, 10);
        assert!(200 <= sampler_cap(tight) && !fits_open_files(200, tight));
        assert!(fits_open_files(110, tight) && !fits_open_files(119, tight));
        let msg = sampler_cap_error(42, 2, 100, sampler_cap(tight), tight);
        assert!(msg.starts_with("target process 42 requires 200 hardware watchpoint samplers (2 slots * 100 threads): each sampler is one open file and the open-file limit is 128 (hard 128); raise the hard limit to at least 274"), "{msg}");
    }

    #[test]
    fn open_files_count_only_numbers_under_the_soft_limit_without_the_listing_handle() {
        // stdin/stdout/stderr, the listing handle 3, and 100 inherited descriptors at 200..300.
        let mut numbers = vec![0, 1, 2, 3];
        numbers.extend(200..300);
        assert_eq!(occupied_below(&numbers, 128), 3);
        assert!(fits_open_files(125, limit(128, 128, occupied_below(&numbers, 128))));
        assert_eq!(occupied_below(&numbers, 1024), 103);
        assert_eq!(occupied_below(&[], 1024), 0);
    }

    #[test]
    fn new_limits_count_descriptors_numbered_above_the_old_one() {
        // Soft 128 with 3 low descriptors and 4000 inherited at 200..4200, hard 8192.
        let split = FdLimit { soft: 128, hard: 8192, open: 3, open_total: 4003 };
        // The raise asks for room for the ceiling on top of every open descriptor.
        assert_eq!(wanted_soft_limit(1000, split), Some(4096 + 4003 + 64));
        // The advice for 200 samplers on soft = hard = 128 with 170 inherited at 130..300 leaves
        // room for them all: 200 + 173 + 64.
        let split = FdLimit { soft: 128, hard: 128, open: 3, open_total: 173 };
        let msg = sampler_cap_error(42, 2, 100, sampler_cap(split), split);
        assert!(msg.contains("raise the hard limit to at least 437"), "{msg}");
    }

    #[test]
    fn refusal_above_the_ceiling_names_it_not_the_open_file_cap() {
        let msg = sampler_cap_error(42, 4, 2000, 950, limit(1024, 1024, 10));
        assert!(msg.contains("(4 slots * 2000 threads), more than the 4096 one session opens"), "{msg}");
        assert!(!msg.contains("ulimit"), "{msg}");
    }
}
