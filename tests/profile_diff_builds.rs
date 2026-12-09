/*
 * XRef — profile diff --other across two builds with many sampled functions (#313)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Builds `tests/fixtures/many_functions.c` with `flags` and records it for two seconds; none when
/// this machine has no compiler or cannot sample.
fn record(dir: &Path, name: &str, flags: &[&str]) -> Option<(PathBuf, PathBuf)> {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/many_functions.c");
    let program = dir.join(name);
    let built = Command::new("cc").args(["-O2"]).args(flags).arg("-o").arg(&program).arg(&source).status();
    if !built.is_ok_and(|status| status.success()) {
        eprintln!("skipped: no C compiler");
        return None;
    }
    let mut target = Command::new(&program).stdout(Stdio::piped()).spawn().unwrap();
    let mut ready = String::new();
    BufReader::new(target.stdout.take().unwrap()).read_line(&mut ready).unwrap();
    let recording = dir.join(format!("{name}.xprof"));
    let pid = target.id().to_string();
    let recorded = Command::new(env!("CARGO_BIN_EXE_xref"))
        .arg("-b")
        .arg(&program)
        .args(["live", "profile", "--pid", &pid, "--duration", "2s", "--out"])
        .arg(&recording)
        .output()
        .unwrap();
    let _ = target.kill();
    let _ = target.wait();
    if !recorded.status.success() {
        eprintln!("skipped: this machine cannot sample: {}", String::from_utf8_lossy(&recorded.stderr));
        return None;
    }
    Some((program, recording))
}

/// `profile diff --json` of BEFORE (built as `before`) and AFTER (another build): its rows.
fn diff(before: &(PathBuf, PathBuf), after: &(PathBuf, PathBuf)) -> Vec<serde_json::Value> {
    let output = Command::new(env!("CARGO_BIN_EXE_xref"))
        .arg("-b")
        .arg(&before.0)
        .args(["profile", "diff"])
        .arg(&before.1)
        .arg(&after.1)
        .arg("--other")
        .arg(&after.0)
        .args(["--top", "128", "--json"])
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let diff: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    diff["rows"].as_array().unwrap().clone()
}

/// The pairing of `work_N` and its change in share, from its row.
fn work(rows: &[serde_json::Value], n: usize) -> Option<(String, f64)> {
    let name = format!("work_{n}");
    let row = rows.iter().find(|row| row["before_label"].as_str().is_some_and(|label| label.ends_with(&name)))?;
    Some((row["pairing"].as_str()?.to_owned(), row["delta_percent"].as_f64()?))
}

#[test]
fn two_builds_with_many_sampled_functions_pair_and_diff() {
    let dir = std::env::temp_dir().join(format!("xref-diff-builds-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    // With symbols: every function pairs by its name, and the one slower function rises most.
    let Some(before) = record(&dir, "named_before", &["-g"]) else { return };
    let Some(after) = record(&dir, "named_after", &["-g", "-DSLOWER=17"]) else { return };
    let rows = diff(&before, &after);
    let named = rows.iter().filter(|row| row["pairing"] == "by_name").count();
    assert!(named > 64, "{named} functions paired by name: {rows:?}");
    let (pairing, delta) = work(&rows, 17).unwrap_or_else(|| panic!("work_17: {rows:?}"));
    assert_eq!(pairing, "by_name");
    let most = rows.iter().filter_map(|row| row["delta_percent"].as_f64()).fold(f64::MIN, f64::max);
    assert!(delta > 5.0 && (delta - most).abs() < f64::EPSILON, "work_17 {delta:+.2}%, largest {most:+.2}%");
    // Stripped: no names, so more than 64 functions go to the code matcher in one request.
    let Some(before) = record(&dir, "stripped_before", &["-s"]) else { return };
    let Some(after) = record(&dir, "stripped_after", &["-s", "-DSLOWER=17"]) else { return };
    let rows = diff(&before, &after);
    let matched = rows.iter().filter(|row| row["pairing"] == "heuristic").count();
    assert!(matched > 64, "{matched} functions paired by code: {rows:?}");
    let _ = std::fs::remove_dir_all(&dir);
}
