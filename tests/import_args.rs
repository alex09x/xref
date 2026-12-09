/*
 * XRef — `args` and `callers` of an import by name (#308)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::Path;
use std::process::Command;

fn xref(program: &Path, args: &[&str]) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_xref")).arg("-b").arg(program).args(args).output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    String::from_utf8(output.stdout).unwrap()
}

/// tests/fixtures/callsite.c calls memcpy with 144 and 256 bytes: through the PLT, and with
/// `-fno-plt` through its GOT slot.
#[test]
fn args_and_callers_take_an_import_name() {
    let dir = std::env::temp_dir().join(format!("xref-import-args-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/callsite.c");
    for (name, extra) in [("plt", None), ("got", Some("-fno-plt"))] {
        let program = dir.join(name);
        let mut compile = Command::new("cc");
        compile
            .args(["-O2", "-g", "-U_FORTIFY_SOURCE", "-fno-builtin"])
            .args(extra)
            .arg("-o")
            .arg(&program)
            .arg(&source);
        if !compile.status().is_ok_and(|status| status.success()) {
            eprintln!("skipped: no C compiler");
            return;
        }
        let args = xref(&program, &["args", "memcpy"]);
        assert!(args.starts_with("import memcpy: "), "{name}: {args}");
        assert!(args.contains("2 call sites"), "{name}: {args}");
        assert!(args.contains("rdx=0x90") && args.contains("rdx=0x100"), "{name}: {args}");
        let callers = xref(&program, &["callers", "memcpy"]);
        let calls = callers.lines().filter(|line| line.contains(" in ") && line.contains("pump")).count();
        assert_eq!(calls, 2, "{name}: {callers}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// `tests/fixtures/import_calls.c`, built with `-fno-plt`: four calls of memcpy through its GOT slot
/// in two functions, by name and by slot; `--filter` keeps the two 144-byte copies.
#[test]
fn calls_through_a_got_slot_are_found_by_name_and_by_slot() {
    let dir = std::env::temp_dir().join(format!("xref-import-slot-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/import_calls.c");
    let program = dir.join("import_calls");
    let built = Command::new("cc")
        .args(["-O2", "-g", "-U_FORTIFY_SOURCE", "-fno-builtin", "-fno-plt", "-o"])
        .arg(&program)
        .arg(&source)
        .status();
    if !built.is_ok_and(|status| status.success()) {
        eprintln!("skipped: no C compiler");
        return;
    }
    let sym = xref(&program, &["sym", "memcpy"]);
    let slot = sym.lines().find(|line| line.ends_with("memcpy (import, GOT slot)")).unwrap_or_else(|| panic!("{sym}"));
    let slot = slot.split_whitespace().next().unwrap().to_owned();
    for spec in ["memcpy", slot.as_str()] {
        let callers = xref(&program, &["callers", spec]);
        let calls: Vec<&str> = callers.lines().filter(|line| line.contains(" in ") && line.contains("call")).collect();
        assert_eq!(calls.len(), 4, "{spec}: {callers}");
        assert_eq!(calls.iter().filter(|line| line.contains("copy_records")).count(), 3, "{callers}");
        assert_eq!(calls.iter().filter(|line| line.contains("copy_key")).count(), 1, "{callers}");
        let args = xref(&program, &["args", spec]);
        assert!(args.contains("4 call sites"), "{spec}: {args}");
    }
    let filtered = xref(&program, &["args", "memcpy", "--filter", "rdx == 144"]);
    let satisfiable: Vec<&str> = filtered.lines().filter(|line| line.contains("  satisfiable  ")).collect();
    assert_eq!(satisfiable.len(), 2, "{filtered}");
    assert!(satisfiable.iter().all(|line| line.contains("rdx=0x90")), "{filtered}");
    assert!(filtered.contains("4 call sites (2 unsatisfiable, 2 satisfiable, 0 unknown)"), "{filtered}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// `path main memcpy` ends at the import, through each function that calls it.
#[test]
fn path_ends_at_an_import() {
    let dir = std::env::temp_dir().join(format!("xref-import-path-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/import_calls.c");
    let program = dir.join("import_calls");
    let built = Command::new("cc")
        .args(["-O2", "-g", "-U_FORTIFY_SOURCE", "-fno-builtin", "-fno-plt", "-o"])
        .arg(&program)
        .arg(&source)
        .status();
    if !built.is_ok_and(|status| status.success()) {
        eprintln!("skipped: no C compiler");
        return;
    }
    let paths = xref(&program, &["path", "main", "memcpy"]);
    for name in ["copy_records", "copy_key"] {
        assert!(
            paths.lines().any(|line| line.contains(&format!("{name} -> ")) && line.contains("memcpy (import)")),
            "{name}: {paths}"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}
