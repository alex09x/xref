/*
 * XRef — End-to-end tests of `xref errors` on a compiled ~50-variant error enum
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

#![cfg(all(target_os = "linux", target_arch = "x86_64"))]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
    sync::OnceLock,
};

/// The `Display` messages of `tests/fixtures/errors_table.rs`, in variant order.
const TEMPLATES: [&str; 50] = [
    "connection refused by peer",
    "bad port {}",
    "configuration file is empty",
    "expected {} bytes, got {}",
    "permission denied for the store",
    "unknown user id {}",
    "the queue is full",
    "range {}..{} is empty",
    "the journal is corrupt",
    "retry limit {} reached",
    "a lock is already held",
    "user {} lacks role {}",
    "the session has expired",
    "missing key {}",
    "no route to the cluster",
    "file {} line {} is malformed",
    "the snapshot is missing",
    "invalid offset {}",
    "the index is out of date",
    "version {} conflicts with {}",
    "checksum mismatch in the header",
    "table {} not found",
    "the stream ended early",
    "node {} rejected term {}",
    "the token was revoked",
    "timeout after {} ms",
    "the archive is read only",
    "slot {} holds {}",
    "quota exhausted for today",
    "disk {} is full",
    "the backup is incomplete",
    "budget {} below cost {}",
    "the replica is lagging",
    "protocol version {} unsupported",
    "the schema is unknown",
    "key {} hashes to {}",
    "the request was cancelled",
    "record {} was deleted",
    "the cache is cold",
    "pipe {} closed by {}",
    "the shard is offline",
    "host {} unreachable",
    "the handshake failed",
    "the volume is unmounted",
    "column {} is ambiguous",
    "the payload is too large",
    "the clock is skewed",
    "invalid flag {}",
    "negative balance {}",
    "page {} is torn",
];

/// The variants `--cfg inserted` adds after index 19.
const INSERTED: [&str; 4] =
    ["the ledger is sealed", "the mirror is stale", "the certificate expired", "the tenant is suspended"];

/// The fixture built once per test process: `this` without and `other` with `--cfg inserted`.
fn binaries() -> &'static PathBuf {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        let dir = std::env::temp_dir().join(format!("xref-errors-table-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/errors_table.rs");
        for (name, cfg) in [("this", None), ("other", Some("inserted"))] {
            let mut rustc = Command::new("rustc");
            rustc.args(["-C", "opt-level=2", "-C", "strip=symbols"]).arg(&source).arg("-o").arg(dir.join(name));
            if let Some(cfg) = cfg {
                rustc.args(["--cfg", cfg]);
            }
            let built = rustc.output().unwrap();
            assert!(built.status.success(), "{}", String::from_utf8_lossy(&built.stderr));
        }
        dir
    })
}

fn xref(bin: &str, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_xref")).arg("-b").arg(binaries().join(bin)).args(args).output().unwrap()
}

fn stdout(output: &Output) -> String {
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    String::from_utf8(output.stdout.clone()).unwrap()
}

fn expected_row(index: usize, template: &str) -> String {
    format!("{index} ({index:#x})  {template:?}  {} placeholders", template.matches("{}").count())
}

#[test]
fn errors_table_e2e_lists_every_variant_with_its_template_in_order() {
    let listing = stdout(&xref("this", &["errors", "the queue is full"]));
    let mut lines = listing.lines();
    let header = lines.next().unwrap();
    assert!(header.contains("jump table  50 variants  confidence high"), "{listing}");
    let rows: Vec<&str> = lines.filter(|l| !l.starts_with("note: ")).collect();
    let expected: Vec<String> = TEMPLATES.iter().enumerate().map(|(i, t)| expected_row(i, t)).collect();
    assert_eq!(rows, expected, "{listing}");
    // A two-argument template found by its second piece, and an address inside the function,
    // give the same listing.
    assert_eq!(stdout(&xref("this", &["errors", " conflicts with "])), listing);
    let table = header.split("  table ").nth(1).unwrap().split(' ').next().unwrap();
    let start = header.strip_prefix("function ").unwrap().split("..").next().unwrap();
    assert_eq!(stdout(&xref("this", &["errors", start, "--table", table])), listing);
}

#[test]
fn errors_table_e2e_json_parses_and_matches_the_text() {
    let json: serde_json::Value =
        serde_json::from_str(&stdout(&xref("this", &["errors", "bad port", "--json"]))).unwrap();
    assert_eq!(json["schema_version"], 1);
    assert_eq!(json["form"], "jump_table");
    assert_eq!(json["confidence"], "high");
    assert_eq!(json["variants"], 50);
    let rows = json["rows"].as_array().unwrap();
    let got: Vec<(u64, &str, u64)> = rows
        .iter()
        .map(|r| (r["index"].as_u64().unwrap(), r["template"].as_str().unwrap(), r["placeholders"].as_u64().unwrap()))
        .collect();
    let want: Vec<(u64, &str, u64)> =
        (0u64..).zip(TEMPLATES).map(|(i, t)| (i, t, u64::try_from(t.matches("{}").count()).unwrap())).collect();
    assert_eq!(got, want);
}

#[test]
fn errors_table_e2e_diff_reports_the_inserted_variants_and_the_shift() {
    let other = binaries().join("other");
    let text = stdout(&xref("this", &["errors", "the queue is full", "--diff", other.to_str().unwrap()]));
    assert!(text.contains("unchanged:\n  0..=19\n"), "{text}");
    assert!(text.contains("shifted:\n  20..=49 -> +4  (other 24..=53)\n"), "{text}");
    assert!(text.contains("only in this: none\n") && text.contains("changed: none\n"), "{text}");
    let inserted: Vec<String> = (20..).zip(INSERTED).map(|(i, t)| format!("  {}", expected_row(i, t))).collect();
    assert!(text.contains(&format!("only in other:\n{}\n", inserted.join("\n"))), "{text}");

    let json: serde_json::Value = serde_json::from_str(&stdout(&xref(
        "this",
        &["errors", "the queue is full", "--diff", other.to_str().unwrap(), "--json"],
    )))
    .unwrap();
    assert_eq!(json["schema_version"], 1);
    assert_eq!(json["other"]["variants"], 54);
    let only: Vec<&str> =
        json["only_other"].as_array().unwrap().iter().map(|r| r["template"].as_str().unwrap()).collect();
    assert_eq!(only, INSERTED);
    assert_eq!(json["shifted"][0]["this_start"], 20);
    assert_eq!(json["shifted"][0]["this_end"], 49);
    assert_eq!(json["shifted"][0]["other_start"], 24);
    assert_eq!(json["shifted"][0]["delta"], 4);
    assert_eq!(json["unchanged"][0]["this_end"], 19);
    assert!(json["only_this"].as_array().unwrap().is_empty() && json["changed"].as_array().unwrap().is_empty());
}

#[test]
fn errors_table_e2e_a_text_not_in_the_binary_exits_non_zero() {
    let output = xref("this", &["errors", "no such message anywhere"]);
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("not found"));
}
