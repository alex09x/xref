/*
 * XRef — `live stat` end to end: exact instruction totals of a known loop, with and without the
 * threads a thread creates (#284)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

const MAIN: u64 = 400_000_000;
const WORKER: u64 = 200_000_000;

/// Builds `tests/fixtures/stat_loop.c`; `None` without a C compiler.
fn build(dir: &Path) -> Option<PathBuf> {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/stat_loop.c");
    let out = dir.join("stat_loop");
    let built = Command::new("cc").args(["-O2", "-pthread", "-o"]).arg(&out).arg(source).status().ok()?;
    built.success().then_some(out)
}

/// Starts `xref live stat ARGS --json` and waits until it counts; `None` (with the reason) when
/// this machine cannot count (no PMU, `perf_event_paranoid`).
fn stat(args: &[String]) -> Result<Child, String> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_xref"))
        .args(["live", "stat", "--json", "-e", "instructions"])
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stderr = BufReader::new(child.stderr.take().unwrap());
    let mut line = String::new();
    stderr.read_line(&mut line).unwrap();
    if line.contains("xref: counting") {
        return Ok(child);
    }
    let mut rest = String::new();
    let _ = stderr.read_to_string(&mut rest);
    let _ = child.wait();
    Err(format!("{line}{rest}"))
}

fn instructions(report: &serde_json::Value, tid: Option<u64>) -> u64 {
    let thread =
        |tid: u64| &report["threads"].as_array().unwrap().iter().find(|thread| thread["tid"] == tid).unwrap()["counts"];
    let counts = tid.map_or_else(|| &report["total"], thread);
    counts[0]["value"].as_u64().unwrap()
}

#[test]
fn live_stat_counts_a_known_loop_with_and_without_the_threads_it_creates() {
    let dir = std::env::temp_dir().join(format!("xref-live-stat-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let Some(program) = build(&dir) else {
        eprintln!("skipped: no C compiler");
        return;
    };
    let mut target = Command::new(&program)
        .args([MAIN.to_string(), WORKER.to_string()])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut ready = String::new();
    BufReader::new(target.stdout.take().unwrap()).read_line(&mut ready).unwrap();
    assert_eq!(ready.trim(), "ready");
    let pid = target.id().to_string();
    let counters = stat(&["--pid".to_owned(), pid.clone()])
        .and_then(|process| stat(&["--tid".to_owned(), pid.clone()]).map(|thread| (process, thread)));
    let (process, thread) = match counters {
        Ok(both) => both,
        Err(reason) => {
            let _ = target.kill();
            let _ = target.wait();
            eprintln!("skipped: this machine cannot count: {reason}");
            return;
        }
    };
    target.stdin.take().unwrap().write_all(b"\n").unwrap();
    let exited = target.wait().unwrap();
    assert!(exited.success());
    let report = |child: Child| -> serde_json::Value {
        let output = child.wait_with_output().unwrap();
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        serde_json::from_slice(&output.stdout).unwrap()
    };
    let process = report(process);
    let thread = report(thread);
    let tid: u64 = pid.parse().unwrap();
    // The loops are exact; around them run a few thousand instructions of libc (read's return,
    // pthread_create and _join, exit), well inside 0.01%.
    let close = |counted: u64, loop_total: u64| counted >= loop_total && counted - loop_total < loop_total / 10_000;
    let own = instructions(&thread, Some(tid));
    assert!(close(own, 3 * MAIN), "--tid counts the main thread alone: {own} vs {}", 3 * MAIN);
    assert_eq!(thread["inherit"], false);
    assert_eq!(thread["stop_reason"], "threads_exited");
    let all = instructions(&process, None);
    assert!(close(all, 3 * (MAIN + WORKER)), "--pid counts the worker too: {all} vs {}", 3 * (MAIN + WORKER));
    assert_eq!(process["stop_reason"], "process_exited");
    assert!(process["threads_created_after_attach"].as_u64().unwrap() <= 1);
    let counted = &process["total"][0];
    assert!(counted["time_enabled_ns"].as_u64().unwrap() > 0, "{counted}");
    assert_eq!(counted["time_enabled_ns"], counted["time_running_ns"], "one counter per thread is not multiplexed");
    let _ = std::fs::remove_dir_all(&dir);
}
