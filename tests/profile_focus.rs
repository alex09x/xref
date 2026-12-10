/*
 * XRef — profile report --of FN by line, caller and caller path; --exclude (#288, #289, #290)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::cast_precision_loss)]

use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Command, Stdio};

fn xref(program: &Path, args: &[&str]) -> serde_json::Value {
    let output = Command::new(env!("CARGO_BIN_EXE_xref")).arg("-b").arg(program).args(args).output().unwrap();
    assert!(output.status.success(), "{args:?}: {}", String::from_utf8_lossy(&output.stderr));
    serde_json::from_slice(&output.stdout).unwrap()
}

fn rows(report: &serde_json::Value) -> Vec<(Vec<String>, f64)> {
    report["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| {
            let parts =
                row["row"]["parts"].as_array().unwrap().iter().map(|p| p.as_str().unwrap().to_owned()).collect();
            (parts, row["row"]["percent_of_function"].as_f64().unwrap())
        })
        .collect()
}

#[test]
fn of_reports_lines_callers_paths_and_exclude_drops_a_pass() {
    let dir = std::env::temp_dir().join(format!("xref-profile-focus-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/focus.c");
    let program = dir.join("focus");
    let built = Command::new("cc").args(["-O2", "-g", "-fno-builtin", "-o"]).arg(&program).arg(&source).status();
    if !built.is_ok_and(|status| status.success()) {
        eprintln!("skipped: no C compiler");
        return;
    }
    let mut target = Command::new(&program).stdout(Stdio::piped()).spawn().unwrap();
    let mut ready = String::new();
    BufReader::new(target.stdout.take().unwrap()).read_line(&mut ready).unwrap();
    let recording = dir.join("focus.xprof");
    let pid = target.id().to_string();
    let recorded = Command::new(env!("CARGO_BIN_EXE_xref"))
        .arg("-b")
        .arg(&program)
        .args(["live", "profile", "--pid", &pid, "--duration", "3s", "--out", recording.to_str().unwrap()])
        .output()
        .unwrap();
    let _ = target.kill();
    let _ = target.wait();
    if !recorded.status.success() {
        eprintln!("skipped: this machine cannot sample: {}", String::from_utf8_lossy(&recorded.stderr));
        return;
    }
    let path = recording.to_str().unwrap();
    // #288: the lines of scan, each with the helper inlined there; they add up to scan's samples.
    let lines = xref(&program, &["profile", "report", path, "--by", "line", "--of", "scan", "--json"]);
    let lines = rows(&lines);
    let callee = |name: &str| {
        lines
            .iter()
            .find(|(parts, _)| parts[2] == format!("target:{name}"))
            .unwrap_or_else(|| panic!("{name}: {lines:?}"))
    };
    let (small, large) = (callee("lookup_small"), callee("lookup_large"));
    assert_ne!(small.0[1], large.0[1], "two lines of scan: {lines:?}");
    assert!(small.0[1].contains("focus.c:") && large.0[1].contains("focus.c:"), "{lines:?}");
    assert!(large.1 > small.1, "lookup_large runs three times as long: {lines:?}");
    let total: f64 = lines.iter().map(|(_, share)| share).sum();
    assert!((total - 100.0).abs() < 0.01, "{lines:?}");
    // #289: memcmp of the C library, by its callers; hash_block by the two paths above it.
    let callers = rows(&xref(&program, &["profile", "report", path, "--by", "caller", "--of", "*memcmp*", "--json"]));
    for name in ["compare_left", "compare_right"] {
        assert!(
            callers.iter().any(|(parts, share)| parts[1] == format!("target:{name}") && *share > 20.0),
            "{name}: {callers:?}"
        );
    }
    let total: f64 = callers.iter().map(|(_, share)| share).sum();
    assert!((total - 100.0).abs() < 0.01, "{callers:?}");
    let paths = rows(&xref(
        &program,
        &["profile", "report", path, "--by", "caller-path", "--of", "hash_block", "--depth", "2", "--json"],
    ));
    for name in ["path_one", "path_two"] {
        assert!(
            paths.iter().any(|(parts, _)| parts.len() == 3
                && parts[1] == format!("target:{name}")
                && parts[2] == "target:main"),
            "{name}: {paths:?}"
        );
    }
    // A function that only exists inlined is found through the frame it is inlined in, and a
    // pattern no frame matches says so instead of printing an empty table.
    let inlined =
        rows(&xref(&program, &["profile", "report", path, "--by", "caller", "--of", "lookup_large", "--json"]));
    assert!(inlined.iter().any(|(parts, _)| parts[1] == "target:scan"), "{inlined:?}");
    let none = Command::new(env!("CARGO_BIN_EXE_xref"))
        .arg("-b")
        .arg(&program)
        .args(["profile", "report", path, "--by", "line", "--of", "no_such_function_anywhere"])
        .output()
        .unwrap();
    assert!(!none.status.success());
    assert!(String::from_utf8_lossy(&none.stderr).contains("no sample passes through the --of function"));
    // #290: verify_state left out; its share is the excluded share, and the rest sum to 100%.
    let all = xref(&program, &["profile", "report", path, "--top", "1000", "--json"]);
    let verify = all["functions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["label"] == "target:verify_state")
        .map_or(0.0, |row| row["total_percent"].as_f64().unwrap());
    let kept = xref(&program, &["profile", "report", path, "--top", "1000", "--exclude", "verify*", "--json"]);
    let (samples, excluded) =
        (kept["samples"].as_u64().unwrap() as f64, kept["excluded_samples"].as_u64().unwrap() as f64);
    assert!(
        (excluded * 100.0 / (samples + excluded) - verify).abs() < 0.5,
        "excluded {excluded} of {} vs {verify}%",
        samples + excluded
    );
    assert!(kept["functions"].as_array().unwrap().iter().all(|row| row["label"] != "target:verify_state"));
    let shares: f64 =
        kept["functions"].as_array().unwrap().iter().map(|row| row["self_percent"].as_f64().unwrap()).sum();
    assert!((shares - 100.0).abs() < 0.5, "{shares}");
    let total = xref(
        &program,
        &["profile", "report", path, "--top", "1000", "--exclude", "verify*", "--share", "total", "--json"],
    );
    let shares: f64 =
        total["functions"].as_array().unwrap().iter().map(|row| row["self_percent"].as_f64().unwrap()).sum();
    assert!((shares - (100.0 - verify)).abs() < 0.5, "{shares} vs {}", 100.0 - verify);
    let _ = std::fs::remove_dir_all(&dir);
}
