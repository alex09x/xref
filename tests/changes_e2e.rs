/*
 * XRef — `changes` end to end: two builds of one program that differ by four things
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]
#![allow(clippy::unwrap_used, clippy::expect_used)] // Assertions against the fixture's own source.
use serde_json::Value;
use std::{
    fs,
    ops::RangeInclusive,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::OnceLock,
};

/// The fixture in two builds, both stripped: `base`, and `next` with one new optional field, one
/// new error variant, one changed constant and one new early return.
struct Builds {
    base: PathBuf,
    next: PathBuf,
}

fn build(feature: Option<&str>, name: &str) -> PathBuf {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let target = root.join("target/tests/changes-fixture").join(name);
    let builder = std::env::var("XREF_TEST_RUST_BUILDER").unwrap_or_else(|_| "cargo".to_owned());
    assert!(builder == "cargo" || builder == "mitts", "unknown explicit fixture builder");
    let mut command = Command::new(&builder);
    command.args(["build", "--release", "--manifest-path", "tests/fixtures/changes/Cargo.toml", "--target-dir"]);
    command.arg(&target).current_dir(&root);
    if let Some(feature) = feature {
        command.args(["--features", feature]);
    }
    if builder == "mitts" {
        command.arg("--native");
    } else {
        command.args(["--locked", "--offline"]);
    }
    let built = command.output().expect("spawn the explicit Rust fixture builder");
    assert!(built.status.success(), "{command:?}: {}", String::from_utf8_lossy(&built.stderr));
    let stripped = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("changes-{name}-{}", std::process::id()));
    let mut strip = Command::new("objcopy");
    strip.args(["--strip-all", "--keep-section=.eh_frame"]).arg(target.join("release/changes_fixture")).arg(&stripped);
    let done = strip.output().expect("spawn objcopy");
    assert!(done.status.success(), "{strip:?}: {}", String::from_utf8_lossy(&done.stderr));
    stripped
}

fn builds() -> &'static Builds {
    static BUILDS: OnceLock<Builds> = OnceLock::new();
    BUILDS.get_or_init(|| Builds { base: build(None, "base"), next: build(Some("next"), "next") })
}

/// `xref changes` with two positional paths and no `--bin`.
fn changes(old: &Path, new: &Path, json: bool) -> String {
    let mut command = Command::new(env!("CARGO_BIN_EXE_xref"));
    command.args(["changes", "--top", "200"]).arg(old).arg(new);
    if json {
        command.arg("--json");
    }
    let output = command.output().expect("spawn xref");
    assert!(output.status.success(), "{command:?}: {}", String::from_utf8_lossy(&output.stderr));
    String::from_utf8(output.stdout).unwrap()
}

fn report(old: &Path, new: &Path) -> Value {
    serde_json::from_str(&changes(old, new, true)).unwrap()
}

const SECTIONS: [&str; 7] =
    ["serde", "errors", "constants", "immediates", "control_flow", "new_functions", "removed_functions"];

fn rows<'a>(report: &'a Value, section: &str) -> &'a Vec<Value> {
    report[section]["rows"].as_array().unwrap_or_else(|| panic!("no {section} rows in {report:#}"))
}

/// The source lines of the fixture from the line holding `from` to the line holding `to`.
fn lines(from: &str, to: &str) -> RangeInclusive<u64> {
    let source =
        fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/changes/src/main.rs")).unwrap();
    let at = |text: &str, after: usize| {
        source.lines().enumerate().skip(after).find(|(_, line)| line.contains(text)).map(|(n, _)| n).unwrap()
    };
    let start = at(from, 0);
    let end = at(to, start);
    u64::try_from(start + 1).unwrap()..=u64::try_from(end + 1).unwrap()
}

/// The source line of a function row, when it has one in the fixture's own file.
fn line(row: &Value) -> Option<u64> {
    let (file, line) = row["location"].as_str()?.rsplit_once(':')?;
    file.ends_with("src/main.rs").then(|| line.parse().ok()).flatten()
}

/// The function rows of `section` located in `span`.
fn located<'a>(report: &'a Value, section: &str, span: &RangeInclusive<u64>) -> Vec<&'a Value> {
    rows(report, section).iter().filter(|row| line(row).is_some_and(|l| span.contains(&l))).collect()
}

const FUNCTION_SECTIONS: [&str; 4] = ["constants", "control_flow", "new_functions", "removed_functions"];

#[test]
fn changes_e2e_shows_each_of_the_four_changes_once_in_its_own_section() {
    let b = builds();
    let r = report(&b.base, &b.next);
    let serde = rows(&r, "serde");
    assert_eq!(serde.len(), 1, "{serde:#?}");
    assert_eq!((serde[0]["type"].as_str(), serde[0]["change"].as_str()), (Some("Settings"), Some("field_added")));
    assert!(serde[0]["other"].as_str().unwrap().contains("retries"), "{serde:#?}");

    let errors = rows(&r, "errors");
    let new: Vec<&Value> = errors.iter().filter(|row| row["change"] == "new").collect();
    assert_eq!(new.len(), 1, "{errors:#?}");
    assert_eq!(new[0]["new_template"], "store throttled for {} ms");
    let shifted: Vec<&Value> = errors.iter().filter(|row| row["change"] == "shifted").collect();
    assert!(!shifted.is_empty() && shifted.iter().all(|row| row["delta"] == 1), "{errors:#?}");
    assert_eq!(new.len() + shifted.len(), errors.len(), "no removed or reworded message: {errors:#?}");

    let limited = lines("fn within_limit", "The new early return");
    let constant = located(&r, "constants", &limited);
    assert_eq!(constant.len(), 1, "{:#?}", r["constants"]);
    assert_eq!(constant[0]["constants_gone"], serde_json::json!([1000]), "{constant:#?}");
    assert_eq!(constant[0]["constants_new"], serde_json::json!([1500]), "{constant:#?}");
    assert_eq!(constant[0]["paired_by"], "evidence", "{constant:#?}");
    let returned = lines("fn checksum", "changes-fixture: others begin");
    let flow = located(&r, "control_flow", &returned);
    assert_eq!(flow.len(), 1, "{:#?}", r["control_flow"]);
    assert!(flow[0]["instruction_delta"].as_i64().unwrap() > 0, "{flow:#?}");
    for section in FUNCTION_SECTIONS {
        let expected = usize::from(section == "constants");
        assert_eq!(located(&r, section, &limited).len(), expected, "within_limit once, in constants: {section}");
        let expected = usize::from(section == "control_flow");
        assert_eq!(located(&r, section, &returned).len(), expected, "checksum once, in control flow: {section}");
    }
    assert!(located(&r, "immediates", &limited).is_empty(), "a pair in constants is not repeated");
    let others = lines("changes-fixture: others begin", "changes-fixture: others end");
    for section in FUNCTION_SECTIONS {
        assert!(located(&r, section, &others).is_empty(), "an unchanged function in {section}: {:#?}", r[section]);
    }
    for row in FUNCTION_SECTIONS.iter().take(2).flat_map(|s| rows(&r, s)) {
        assert!(row["old"]["start"].is_string() && row["new"]["start"].is_string(), "{row:#}");
    }
}

/// The rows of each section of the text report, by the section's JSON name.
fn text_rows(text: &str) -> Vec<(String, usize)> {
    let mut out: Vec<(String, usize)> = Vec::new();
    for l in text.lines() {
        if let Some(rest) = l.strip_prefix("  ") {
            let skipped =
                rest.starts_with("note: ") || rest.contains("not shown (--top)") || rest.contains("counted only");
            if let (false, Some(last)) = (skipped, out.last_mut()) {
                last.1 += 1;
            }
        } else if let Some(title) = SECTIONS.iter().find(|s| l.starts_with(&format!("{}:", s.replace('_', " ")))) {
            out.push(((*title).to_owned(), 0));
        } else if let Some(title) = SECTIONS.iter().find(|s| l.starts_with(&format!("{} (", s.replace('_', " ")))) {
            out.push(((*title).to_owned(), 0));
        }
    }
    out
}

#[test]
fn changes_e2e_json_holds_the_rows_of_the_text_report() {
    let b = builds();
    let r = report(&b.base, &b.next);
    let text = changes(&b.base, &b.next, false);
    let expected: Vec<(String, usize)> = SECTIONS.iter().map(|s| ((*s).to_owned(), rows(&r, s).len())).collect();
    assert_eq!(text_rows(&text), expected, "{text}");
    let first = &rows(&r, "constants")[0];
    assert!(text.contains(&format!(
        "old {}..{}",
        first["old"]["start"].as_str().unwrap(),
        first["old"]["end"].as_str().unwrap()
    )));
    assert!(text.contains("gone 1000 (0x3e8)  new 1500 (0x5dc)"), "{text}");
}

#[test]
fn changes_e2e_a_build_against_itself_has_no_row() {
    let b = builds();
    let r = report(&b.base, &b.base);
    for section in SECTIONS {
        assert!(rows(&r, section).is_empty(), "{section}: {:#?}", r[section]);
    }
    assert_eq!(r["counts"]["changed"], 0, "{:#}", r["counts"]);
    assert_eq!(r["old"]["functions"], r["new"]["functions"]);
}

#[test]
fn changes_e2e_a_reader_that_closed_the_pipe_is_no_failure() {
    let b = builds();
    for format in [&[][..], &["--json"][..]] {
        let mut command = Command::new(env!("CARGO_BIN_EXE_xref"));
        command.args(["changes", "--top", "200"]).args(format).arg(&b.base).arg(&b.next);
        command.stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut child = command.spawn().expect("spawn xref");
        // The report is written after both builds are read: the pipe is closed long before.
        drop(child.stdout.take());
        let output = child.wait_with_output().expect("wait for xref");
        let said = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success() && said.is_empty(), "{format:?}: {:?} {said}", output.status);
    }
}
