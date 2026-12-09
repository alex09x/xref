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
