/*
 * XRef — `live alloc` on programs whose allocator is not plain malloc (#291)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Runs `program`, traces it with `live alloc` while it allocates, and returns the report and the
/// program's own `counted BYTES CALLS`; `None` (with the reason) where uprobes cannot be placed.
fn trace(program: &Path, allocator: &str) -> Option<(serde_json::Value, Vec<u64>)> {
    let mut target = Command::new(program).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    let mut output = BufReader::new(target.stdout.take().unwrap());
    let mut line = String::new();
    output.read_line(&mut line).unwrap();
    assert_eq!(line.trim(), "ready");
    let pid = target.id().to_string();
    let tracer = Command::new(env!("CARGO_BIN_EXE_xref"))
        .arg("-b")
        .arg(program)
        .args(["live", "alloc", "--pid", &pid, "--duration", "6s", "--allocator", allocator, "--json"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // The uprobes are placed within a second; then the program allocates.
    std::thread::sleep(std::time::Duration::from_millis(1500));
    let mut input = target.stdin.take().unwrap();
    input.write_all(b"go\n").unwrap();
    line.clear();
    output.read_line(&mut line).unwrap();
    let counted = line.split_whitespace().skip(1).take(2).map(|n| n.parse().unwrap()).collect();
    let finished = tracer.wait_with_output().unwrap();
    input.write_all(b"exit\n").unwrap();
    let _ = target.wait();
    if !finished.status.success() {
        eprintln!("skipped: live alloc cannot place uprobes here: {}", String::from_utf8_lossy(&finished.stderr));
        return None;
    }
    Some((serde_json::from_slice(&finished.stdout).unwrap(), counted))
}

/// The function row (callees included) of the function named `name`.
fn row<'a>(report: &'a serde_json::Value, name: &str) -> &'a serde_json::Value {
    report["functions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["frames"][0].as_str().is_some_and(|frame| frame.ends_with(name)))
        .unwrap_or_else(|| panic!("{name}: {report:#}"))
}

fn build(dir: &Path, compiler: &str, args: &[&str], source: &str, name: &str) -> Option<PathBuf> {
    let program = dir.join(name);
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(source);
    let built = Command::new(compiler).args(args).arg("-o").arg(&program).arg(source).status();
    built.is_ok_and(|status| status.success()).then_some(program)
}

/// Needs uprobes: root, or the capabilities and tracefs access `live alloc` documents.
#[test]
fn live_alloc_counts_a_global_allocator_and_a_linked_mimalloc() {
    let dir = std::env::temp_dir().join(format!("xref-live-alloc-rust-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    // A Rust #[global_allocator] that counts and forwards to the system allocator: its shim ends
    // in libc, so `auto` traces libc, and the Vec growth of grow_vectors matches its own count.
    if let Some(program) = build(&dir, "rustc", &["-O", "-g", "--edition", "2021"], "counting_alloc.rs", "counting")
        && let Some((report, counted)) = trace(&program, "auto")
    {
        assert_eq!(report["allocator"]["kind"], "libc", "{report:#}");
        let grow = row(&report, "grow_vectors");
        assert_eq!(grow["bytes"].as_u64(), Some(counted[0]), "{grow:#} vs {counted:?}");
        assert_eq!(grow["allocations"].as_u64(), Some(counted[1]), "{grow:#} vs {counted:?}");
    }
    // mimalloc's entry points linked into the program: `auto` traces them, not malloc.
    if let Some(program) = build(&dir, "cc", &["-O2", "-g"], "mi_alloc.c", "mi_alloc")
        && let Some((report, counted)) = trace(&program, "auto")
    {
        assert_eq!(report["allocator"]["kind"], "mimalloc", "{report:#}");
        let names = report["allocator"]["entries"].to_string();
        assert!(names.contains("mi_realloc_aligned") && names.contains("mi_free"), "{names}");
        let fill = row(&report, "fill_buffers");
        assert_eq!(fill["bytes"].as_u64(), Some(counted[0]), "{fill:#} vs {counted:?}");
        assert_eq!(fill["allocations"].as_u64(), Some(counted[1]), "{fill:#} vs {counted:?}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}
