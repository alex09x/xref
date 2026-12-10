/*
 * XRef — profile diff over the windows two logs both label (#315)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::cast_precision_loss)]

use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const PATTERN: &str = "block height={label} start_ns={start_ns} end_ns={end_ns}";

/// Builds `tests/fixtures/blocks.c` with `flags`, records it for two seconds and keeps its log:
/// the binary, the recording and the log; none when this machine cannot.
fn record(dir: &Path, name: &str, flags: &[&str]) -> Option<(PathBuf, PathBuf, PathBuf)> {
    record_events(dir, name, flags, &[])
}

/// `record`, sampling `events` (the first leads) instead of the default.
fn record_events(dir: &Path, name: &str, flags: &[&str], events: &[&str]) -> Option<(PathBuf, PathBuf, PathBuf)> {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/blocks.c");
    let program = dir.join(name);
    let built = Command::new("cc").args(["-O2", "-g"]).args(flags).arg("-o").arg(&program).arg(&source).status();
    if !built.is_ok_and(|status| status.success()) {
        eprintln!("skipped: no C compiler");
        return None;
    }
    let mut target = Command::new(&program).stdout(Stdio::piped()).spawn().unwrap();
    let mut log = BufReader::new(target.stdout.take().unwrap());
    let mut ready = String::new();
    log.read_line(&mut ready).unwrap();
    let recording = dir.join(format!("{name}.xprof"));
    let pid = target.id().to_string();
    let recorded = Command::new(env!("CARGO_BIN_EXE_xref"))
        .arg("-b")
        .arg(&program)
        .args(["live", "profile", "--pid", &pid, "--duration", "2s", "--out"])
        .arg(&recording)
        .args(events.iter().flat_map(|event| ["--event", event]))
        .output()
        .unwrap();
    let _ = target.kill();
    let _ = target.wait();
    if !recorded.status.success() {
        eprintln!("skipped: this machine cannot sample: {}", String::from_utf8_lossy(&recorded.stderr));
        return None;
    }
    let mut text = String::new();
    log.read_to_string(&mut text).unwrap();
    let path = dir.join(format!("{name}.log"));
    std::fs::write(&path, text).unwrap();
    Some((program, recording, path))
}

fn diff(before: &(PathBuf, PathBuf, PathBuf), after: &(PathBuf, PathBuf, PathBuf), matched: bool) -> serde_json::Value {
    let mut command = Command::new(env!("CARGO_BIN_EXE_xref"));
    command
        .arg("-b")
        .arg(&before.0)
        .args(["profile", "diff"])
        .arg(&before.1)
        .arg(&after.1)
        .arg("--other")
        .arg(&after.0);
    if matched {
        command.arg("--windows-before").arg(&before.2).arg("--windows-after").arg(&after.2);
        command.args(["--log-pattern", PATTERN]);
    }
    let output = command.args(["--json", "--top", "50"]).output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    serde_json::from_slice(&output.stdout).unwrap()
}

/// The change in share of `name`, 0 when no row has it.
fn delta(diff: &serde_json::Value, name: &str) -> f64 {
    diff["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["before_label"].as_str().is_some_and(|label| label.ends_with(name)))
        .and_then(|row| row["delta_percent"].as_f64())
        .unwrap_or(0.0)
}

#[test]
fn two_runs_compare_over_the_blocks_both_cover() {
    let dir = std::env::temp_dir().join(format!("xref-matched-windows-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let Some(before) = record(&dir, "blocks", &[]) else { return };
    let Some(after) = record(&dir, "blocks_faster", &["-DFASTER"]) else { return };
    let matched = diff(&before, &after, true);
    let windows = &matched["matched_windows"];
    let labels = windows["labels"].as_u64().unwrap();
    assert!(labels >= 10, "{windows}");
    // Each label is one block on each side, and the faster build covers more of them.
    for side in ["before", "after"] {
        assert_eq!(windows[side]["matched"].as_u64(), Some(labels), "{windows}");
        assert!(windows[side]["samples"].as_u64() <= windows[side]["samples_read"].as_u64(), "{windows}");
    }
    let inside = |side: &str| windows[side]["inside_recording"].as_u64().unwrap();
    assert!(inside("after") > inside("before"), "{windows}");
    // The faster common_work is the change of code: its share drops over the same blocks.
    assert!(delta(&matched, "common_work") < -5.0, "{matched}");
    // When BEFORE got past the switch, a diff by time sees late_work grow with the blocks AFTER
    // covers beyond it; over the same blocks the mix is the same and late_work moves far less.
    if inside("before") > 45 {
        let plain = diff(&before, &after, false);
        let (by_time, by_block) = (delta(&plain, "late_work"), delta(&matched, "late_work"));
        assert!(by_time > by_block + 5.0, "late_work by time {by_time:+.2}%, over the same blocks {by_block:+.2}%");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// #345: recordings of several events compare each event over the matched windows, as they do
/// without windows.
#[test]
fn two_runs_of_several_events_compare_each_event_over_the_same_blocks() {
    let dir = std::env::temp_dir().join(format!("xref-matched-windows-events-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let events = ["cycles", "instructions"];
    let Some(before) = record_events(&dir, "blocks", &[], &events) else { return };
    let Some(after) = record_events(&dir, "blocks_faster", &["-DFASTER"], &events) else { return };
    let matched = diff(&before, &after, true);
    assert!(matched["matched_windows"]["labels"].as_u64().unwrap() >= 10, "{matched}");
    for event in events {
        assert!(matched["events"][event]["rows"].is_array(), "{event}: {matched:#}");
    }
    // The faster common_work does half the instructions too: its share of them drops.
    assert!(delta(&matched["events"]["instructions"], "common_work") < -5.0, "{matched:#}");
    let _ = std::fs::remove_dir_all(&dir);
}
