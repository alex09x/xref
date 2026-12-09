/*
 * XRef — `profile report --by callsite` end to end: a profile of two inlined memcpy calls (#286)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::Path;
use std::process::{Command, Stdio};

fn xref(program: &Path, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_xref")).arg("-b").arg(program).args(args).output().unwrap()
}

#[test]
fn callsites_of_a_hot_memcpy_split_by_inlined_helper_with_their_lengths() {
    let dir = std::env::temp_dir().join(format!("xref-profile-callsite-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/callsite.c");
    let program = dir.join("callsite");
    let built = Command::new("cc")
        .args(["-O2", "-g", "-U_FORTIFY_SOURCE", "-fno-builtin", "-o"])
        .arg(&program)
        .arg(source)
        .status();
    if !built.is_ok_and(|status| status.success()) {
        eprintln!("skipped: no C compiler");
        return;
    }
    let mut target = Command::new(&program).arg("400000000").stdout(Stdio::null()).spawn().unwrap();
    let recording = dir.join("copy.xprof");
    let pid = target.id().to_string();
    let recorded = xref(
        &program,
        &["live", "profile", "--pid", &pid, "--duration", "1500ms", "--out", recording.to_str().unwrap()],
    );
    let _ = target.kill();
    let _ = target.wait();
    if !recorded.status.success() {
        eprintln!("skipped: this machine cannot sample: {}", String::from_utf8_lossy(&recorded.stderr));
        return;
    }
    let report = xref(
        &program,
        &["profile", "report", recording.to_str().unwrap(), "--by", "callsite", "--of", "*mem*", "--json"],
    );
    assert!(report.status.success(), "{}", String::from_utf8_lossy(&report.stderr));
    let report: serde_json::Value = serde_json::from_slice(&report.stdout).unwrap();
    let rows = report["rows"].as_array().unwrap();
    let site = |helper: &str| {
        rows.iter().find(|row| row["inline"][0]["function"] == helper).unwrap_or_else(|| panic!("{helper}: {report:#}"))
    };
    for (helper, length) in [("copy_header", 144), ("copy_record", 256)] {
        let row = site(helper);
        assert_eq!(row["inline"][1]["function"], "pump", "{row:#}");
        assert!(
            row["args"].as_array().unwrap().iter().any(|arg| arg["slot"] == "rdx" && arg["value"] == length),
            "{row:#}"
        );
        assert!(row["samples"].as_u64().unwrap() > 0);
    }
    // Every sample in the matched functions is in one row (all are shown under the default --top).
    let rows_total: u64 = rows.iter().map(|row| row["samples"].as_u64().unwrap()).sum();
    assert_eq!(rows_total, report["samples"].as_u64().unwrap(), "{report:#}");
    assert_eq!(report["sites"].as_u64(), u64::try_from(rows.len()).ok());
    let _ = std::fs::remove_dir_all(&dir);
}
