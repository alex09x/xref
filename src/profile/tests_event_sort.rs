/*
 * XRef — tests of `profile report --sort`: the event that ranks the rows of a capture of several
 * events, the first recorded by default (#390)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::float_cmp)]

use super::cli::{GroupBy, ProfileCommand, TimeArgs};
use super::tests_event_rows::{image, recording};

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

/// `profile report` of `path` with `--sort`, `--top`, `--by` and `--of`, as text or JSON.
fn report(
    path: &std::path::Path,
    sort: Option<&str>,
    view: (usize, GroupBy, &[&str]),
    json: bool,
) -> std::result::Result<String, Box<dyn std::error::Error>> {
    let (top, by, of) = view;
    let mut output = Vec::new();
    let command = ProfileCommand::Report {
        profile: path.to_owned(),
        top,
        by,
        json,
        folded: None,
        within: Vec::new(),
        window: None,
        merge_windows: false,
        by_label: false,
        of: of.iter().map(|name| (*name).to_owned()).collect(),
        exclude: Vec::new(),
        share: super::cli::Share::Remaining,
        sort: sort.map(str::to_owned),
        depth: 2,
        time: TimeArgs::default(),
    };
    super::offline_cli::run(&image(), path, command, &mut output)?;
    Ok(String::from_utf8(output)?)
}

/// The rows of a text report: the lines after its `columns:` or `rows:` line.
fn rows(text: &str) -> Vec<&str> {
    let start = text.lines().position(|line| line.starts_with("columns:") || line.starts_with("rows:"));
    text.lines().skip(start.map_or(0, |at| at + 1)).filter(|line| line.contains("target:")).collect()
}

#[test]
fn rows_rank_by_the_leading_event_and_sort_picks_it() -> Result {
    let file = recording(&image())?;
    // fn_1000 has 50 of the 60 cycles; fn_1002 has 10, and every cache miss. The largest share of
    // any event put fn_1002 first; the leading event puts fn_1000 first.
    let text = report(file.path(), None, (30, GroupBy::Function, &[]), false)?;
    assert!(text.contains("event cycles: 60 samples, 6000 counted (leads)"), "{text}");
    assert!(text.contains("columns: self share of cycles, cache-misses, instructions"), "{text}");
    assert!(text.contains("rows ranked by cycles"), "{text}");
    let lines = rows(&text);
    assert!(lines[0].ends_with("target:fn_1000") && lines[0].starts_with("  83.33%    0.00%   83.33%"), "{text}");
    // `--sort cache-misses --top 1`: that event leads, its column first, and `--top` keeps its row.
    let text = report(file.path(), Some("cache-misses"), (1, GroupBy::Function, &[]), false)?;
    assert!(text.contains("event cache-misses: 10 samples, 20 counted (leads)"), "{text}");
    assert!(text.contains("columns: self share of cache-misses, cycles, instructions"), "{text}");
    let lines = rows(&text);
    assert_eq!(lines.len(), 1, "{text}");
    assert!(lines[0].starts_with(" 100.00%   16.67%   16.67%") && lines[0].ends_with("target:fn_1002"), "{text}");
    // The JSON has the same order, in the leading event's rows and in the event columns.
    let json: serde_json::Value =
        serde_json::from_str(&report(file.path(), Some("cache-misses"), (30, GroupBy::Function, &[]), true)?)?;
    assert_eq!(json["events"]["events"], serde_json::json!(["cache-misses", "cycles", "instructions"]), "{json:#}");
    assert_eq!(json["events"]["functions"][0]["label"], "target:fn_1002", "{json:#}");
    assert_eq!(json["samples"], 10, "{json:#}");
    assert_eq!(json["functions"][0]["events"][0]["event"], "cache-misses", "{json:#}");
    Ok(())
}

#[test]
fn views_of_one_event_and_of_fn_read_the_sorted_event() -> Result {
    let file = recording(&image())?;
    // A block view shows one event: it says which, and reads the one `--sort` names.
    let text = report(file.path(), Some("cache-misses"), (30, GroupBy::Block, &[]), false)?;
    assert!(text.contains("rows: samples of cache-misses, the leading event"), "{text}");
    let json: serde_json::Value =
        serde_json::from_str(&report(file.path(), Some("cache-misses"), (30, GroupBy::Block, &[]), true)?)?;
    let blocks = json["blocks"].as_array().ok_or("no blocks")?;
    assert_eq!((blocks.len(), &blocks[0]["start"]), (1, &serde_json::json!(0x1002)), "{json:#}");
    // `--of` rows count each event, the sorted one first.
    let json: serde_json::Value =
        serde_json::from_str(&report(file.path(), Some("instructions"), (30, GroupBy::Caller, &["fn_1002"]), true)?)?;
    assert_eq!(json["rows"][0]["event_counts"][0]["event"], "instructions", "{json:#}");
    assert_eq!(json["rows"][0]["events"]["cycles"], 100.0, "{json:#}");
    // An event the recording did not sample is refused with the ones it did.
    let error = report(file.path(), Some("branch-misses"), (30, GroupBy::Function, &[]), false).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("--sort branch-misses: the report has the events cycles, cache-misses, instructions"),
        "{error}"
    );
    Ok(())
}
