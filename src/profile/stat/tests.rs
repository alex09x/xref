/*
 * XRef — tests of `live stat` arguments, totals, rendering and `stat diff`
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::float_cmp)]

use super::args::{StatArgs, StatDiffArgs, validate_events};
use super::diff::{Side, compare};
use super::report::{Count, OPERATION, StatReport, ThreadCounts, grouped, render};
use std::path::PathBuf;

fn count(event: &str, value: u64) -> Count {
    Count { event: event.to_owned(), value, time_enabled_ns: 1000, time_running_ns: 1000, estimate: None }
}

fn report(totals: &[(&str, u64)]) -> StatReport {
    let mut report = StatReport {
        operation: OPERATION.to_owned(),
        pid: 7,
        comm: "app".to_owned(),
        scope: "process".to_owned(),
        inherit: true,
        events: totals.iter().map(|(event, _)| (*event).to_owned()).collect(),
        elapsed_ns: 2_000_000_000,
        stop_reason: "duration".to_owned(),
        threads: vec![ThreadCounts {
            tid: 7,
            comm: "app".to_owned(),
            exited: false,
            counts: totals.iter().map(|(event, value)| count(event, *value)).collect(),
        }],
        ..StatReport::default()
    };
    report.sum();
    report
}

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|item| (*item).to_owned()).collect()
}

#[test]
fn events_are_known_named_once_and_counted_where_they_happen() {
    assert!(validate_events(&strings(&["instructions", "cycles", "page-faults"]), false).is_ok());
    assert!(validate_events(&strings(&["instructions", "instructions"]), false).unwrap_err().contains("twice"));
    assert!(validate_events(&strings(&["cycles:u"]), false).unwrap_err().contains("unknown event"));
    assert!(validate_events(&strings(&["context-switches"]), false).unwrap_err().contains("--kernel"));
    assert!(validate_events(&strings(&["context-switches"]), true).is_ok());
    assert!(validate_events(&[], false).is_err());
}

#[test]
fn live_stat_needs_a_process_or_threads() {
    let args = StatArgs {
        pid: None,
        tids: Vec::new(),
        events: strings(&["instructions"]),
        duration: None,
        kernel: false,
        json: false,
        out: None,
    };
    assert!(args.validate().unwrap_err().contains("--pid or --tid"));
    assert!(StatArgs { tids: vec![42], ..args.clone() }.validate().is_ok());
    assert_eq!(StatArgs { tids: vec![42], ..args.clone() }.pid(), 0);
    assert!(StatArgs { pid: Some(0), ..args }.validate().is_err());
}

#[test]
fn diff_takes_two_runs_or_two_sides() {
    let paths = |names: &[&str]| names.iter().map(PathBuf::from).collect::<Vec<_>>();
    let two = StatDiffArgs { runs: paths(&["a", "b"]), other: Vec::new(), json: false };
    let (a, b) = two.sides().unwrap();
    assert_eq!((a, b), (paths(&["a"]).as_slice(), paths(&["b"]).as_slice()));
    let sides = StatDiffArgs { runs: paths(&["a1", "a2"]), other: paths(&["b1", "b2", "b3"]), json: false };
    assert_eq!(sides.sides().unwrap().1.len(), 3);
    let three = StatDiffArgs { runs: paths(&["a", "b", "c"]), other: Vec::new(), json: false };
    assert!(three.sides().is_err());
}

#[test]
fn a_multiplexed_count_is_scaled_and_its_total_says_so() {
    let mut whole = count("cycles", 1000);
    let part = Count { time_running_ns: 500, estimate: Some(4000), ..count("cycles", 2000) };
    assert!(!whole.multiplexed() && part.multiplexed());
    whole.add(&part);
    assert_eq!((whole.value, whole.total(), whole.time_enabled_ns, whole.time_running_ns), (3000, 5000, 2000, 1500));
    assert!(whole.multiplexed());
}

#[test]
fn threads_sum_into_the_total() {
    let mut report = report(&[("instructions", 10), ("cycles", 20)]);
    report.threads.push(ThreadCounts {
        tid: 8,
        comm: "worker".to_owned(),
        exited: true,
        counts: vec![count("instructions", 5), count("cycles", 7)],
    });
    report.sum();
    let totals: Vec<(&str, u64, u64)> =
        report.total.iter().map(|total| (total.event.as_str(), total.value, total.time_enabled_ns)).collect();
    assert_eq!(totals, [("instructions", 15, 2000), ("cycles", 27, 2000)]);
    assert!(!report.multiplexed);
    let mut text = Vec::new();
    render(&report, &mut text).unwrap();
    let text = String::from_utf8(text).unwrap();
    assert!(
        text.contains("live stat: pid 7 (app), 2 threads at start, each with the threads it creates, user space"),
        "{text}"
    );
    assert!(text.contains("worker (exited)"), "{text}");
    assert!(text.contains("total"), "{text}");
    assert!(text.contains("instructions per cycle: 0.556"), "{text}");
    assert!(text.contains("threads created after start: 0"), "{text}");
}

#[test]
fn counts_are_grouped_by_thousands() {
    assert_eq!(grouped(0), "0");
    assert_eq!(grouped(999), "999");
    assert_eq!(grouped(1000), "1,000");
    assert_eq!(grouped(3_000_000_123), "3,000,000,123");
}

#[test]
fn a_side_has_a_mean_and_a_spread() {
    let side = Side::of(&[100, 110, 90]).unwrap();
    assert_eq!((side.runs, side.mean, side.min, side.max, side.spread_pct), (3, 100.0, 90, 110, 20.0));
    assert_eq!(Side::of(&[5]).unwrap().spread_pct, 0.0);
    assert!(Side::of(&[]).is_none());
}

#[test]
fn diff_tells_a_change_from_the_noise() {
    let run = |name: &str, instructions: u64, cycles: u64| {
        (PathBuf::from(name), report(&[("instructions", instructions), ("cycles", cycles)]))
    };
    let a = [run("a1", 1000, 500), run("a2", 1002, 510)];
    let b = [run("b1", 1100, 505), run("b2", 1104, 498)];
    let diff = compare(&a, &b);
    let instructions = &diff.events[0];
    assert_eq!((instructions.event.as_str(), instructions.ranges), ("instructions", "separate"));
    assert!((instructions.change_pct.unwrap() - 10.09).abs() < 0.01);
    assert_eq!(diff.events[1].ranges, "overlap");
    let single = compare(&a[..1], &b[..1]);
    assert_eq!(single.events[0].ranges, "single_run");
    let mut text = Vec::new();
    super::diff::render(&diff, &mut text).unwrap();
    let text = String::from_utf8(text).unwrap();
    assert!(text.contains("+10.090%") && text.contains("separate") && text.contains("overlap"), "{text}");
}

#[test]
fn diff_warns_about_missing_events_and_multiplexed_runs() {
    let mut multiplexed = report(&[("instructions", 1000)]);
    multiplexed.threads[0].counts[0].time_running_ns = 500;
    multiplexed.threads[0].counts[0].estimate = Some(2000);
    multiplexed.sum();
    let a = [(PathBuf::from("a"), multiplexed)];
    let b = [(PathBuf::from("b"), report(&[("instructions", 2100), ("cycles", 9)]))];
    let diff = compare(&a, &b);
    assert_eq!(diff.events.len(), 1);
    assert!((diff.events[0].change_pct.unwrap() - 5.0).abs() < 1e-9, "the estimate is compared");
    assert!(diff.warnings.iter().any(|warning| warning.contains("multiplexed")), "{:?}", diff.warnings);
    assert!(diff.warnings.iter().any(|warning| warning.contains("cycles is not counted")), "{:?}", diff.warnings);
}

#[test]
fn a_report_reads_back_from_its_json() {
    let report = report(&[("instructions", 42)]);
    let dir = std::env::temp_dir().join(format!("xref-stat-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("run.json");
    std::fs::write(&path, serde_json::to_string(&report).unwrap()).unwrap();
    let read = super::diff::load(&path).unwrap();
    assert_eq!(read.total, report.total);
    std::fs::write(&path, r#"{"operation":"live_sched"}"#).unwrap();
    assert!(super::diff::load(&path).is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(not(windows))]
#[test]
fn the_command_line_gives_default_events_threads_and_sides() {
    use crate::cli::{Cli, Command};
    use crate::live::cli::LiveSubcommand;
    use clap::Parser;
    let stat = |args: &[&str]| match Cli::try_parse_from(args).unwrap().command {
        Command::Live(live) => match live.subcommand {
            LiveSubcommand::Stat(stat) => stat,
            other => panic!("{other:?}"),
        },
        _ => panic!("not live"),
    };
    assert_eq!(stat(&["xref", "live", "stat", "--pid", "5"]).events, ["instructions", "cycles"]);
    let threads = stat(&["xref", "live", "stat", "--tid", "5", "--tid", "6", "-e", "cycles,page-faults"]);
    assert_eq!((threads.tids, threads.events), (vec![5, 6], strings(&["cycles", "page-faults"])));
    let Command::Stat(command) =
        Cli::try_parse_from(["xref", "stat", "diff", "a1", "a2", "--", "b1", "b2"]).unwrap().command
    else {
        panic!("not stat");
    };
    let super::StatSubcommand::Diff(diff) = command.command;
    assert_eq!((diff.runs.len(), diff.other.len()), (2, 2));
}
