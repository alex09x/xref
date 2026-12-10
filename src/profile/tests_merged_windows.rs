/*
 * XRef — tests of `profile report --windows --merge-windows`: the windows of a file read as one
 * report, or one per label, with every --by view (#368)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */
use super::cli::{GroupBy, ProfileCommand, TimeArgs};
use super::tests_time_windows::{image, recording, windows_file};

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

/// `profile report` of the windows in `list` read as one (`by_label`: one per label).
fn merged(list: &std::path::Path, view: (GroupBy, &[&str], bool), pattern: Option<&str>, json: bool) -> Result<String> {
    let (by, of, by_label) = view;
    let image = image();
    let file = recording(&image)?;
    let mut output = Vec::new();
    let command = ProfileCommand::Report {
        profile: file.path().to_owned(),
        top: 30,
        by,
        json,
        folded: None,
        within: Vec::new(),
        window: None,
        merge_windows: true,
        by_label,
        time: TimeArgs {
            windows: Some(list.to_owned()),
            log_pattern: pattern.map(str::to_owned),
            ..TimeArgs::default()
        },
        of: of.iter().map(|&pattern| pattern.to_owned()).collect(),
        exclude: Vec::new(),
        share: super::cli::Share::Remaining,
        sort: None,
        depth: 2,
    };
    super::offline_cli::run(&image, file.path(), command, &mut output)?;
    Ok(String::from_utf8(output)?)
}

/// The recording has sixty samples 100 ms apart from 10 s; those from 12 s to before 13 s are in
/// `fn_1002`, the others in `fn_1000`.
#[test]
fn reads_the_windows_of_a_file_as_one_report() -> Result {
    // The slow block, the first half second, and an overlap inside the slow block counted once.
    let list = windows_file("12 13 slow\n10 10.5 slow\n12.5 13 slow\n")?;
    let text = merged(list.path(), (GroupBy::Function, &[], false), None, false)?;
    assert!(text.starts_with("15 samples"), "{text}");
    assert!(
        text.contains(
            "merged windows: 3 windows (3 inside the recording) covering 1.500 s of 5.900 s from the first sample \
             (25.4%); 45 samples outside them left out, 0 lost in them"
        ),
        "{text}"
    );
    assert!(text.contains(" 66.67% self   66.67% total         10 target:fn_1002"), "{text}");
    assert!(text.contains(" 33.33% self   33.33% total          5 target:fn_1000"), "{text}");
    let value: serde_json::Value =
        serde_json::from_str(&merged(list.path(), (GroupBy::Function, &[], false), None, true)?)?;
    assert_eq!(value["samples"], 15, "{value:#}");
    let window = &value["time_window"]["merged"];
    assert_eq!((&window["windows"], &window["samples_outside"]), (&3.into(), &45.into()), "{value:#}");
    Ok(())
}

#[test]
fn gives_one_report_per_label() -> Result {
    let list = windows_file("12 13 actions\n10 10.5 begin\n14 14.5 begin\n")?;
    let text = merged(list.path(), (GroupBy::Function, &[], true), None, false)?;
    let begin = text.find("--- label begin (2 of 2) ---").ok_or_else(|| format!("no begin section: {text}"))?;
    let (actions, begin) = text.split_at(begin);
    assert!(actions.starts_with("--- label actions (1 of 2) ---\n10 samples"), "{text}");
    assert!(actions.contains("merged windows actions: 1 window") && actions.contains("target:fn_1002"), "{text}");
    assert!(begin.contains("\n10 samples") && begin.contains("merged windows begin: 2 windows"), "{text}");
    assert!(begin.contains("100.00% self  100.00% total         10 target:fn_1000"), "{text}");
    let value: serde_json::Value =
        serde_json::from_str(&merged(list.path(), (GroupBy::Function, &[], true), None, true)?)?;
    let labels = value["labels"].as_array().ok_or("no labels")?;
    assert_eq!(labels.len(), 2, "{value:#}");
    assert_eq!((&labels[0]["label"], &labels[0]["report"]["samples"]), (&"actions".into(), &10.into()));
    assert_eq!((&labels[1]["label"], &labels[1]["report"]["samples"]), (&"begin".into(), &10.into()));
    // A log pattern without {label} names each window by its line: there is nothing to merge by.
    let log = windows_file("slow step end_ns=13000000000 took_ms=1000\n")?;
    let unlabelled =
        merged(log.path(), (GroupBy::Function, &[], true), Some("end_ns={end_ns} took_ms={duration_ms}"), false);
    assert!(unlabelled.is_err_and(|error| error.to_string().contains("--by-label needs a {label}")));
    Ok(())
}

#[test]
fn takes_the_of_views_over_the_merged_windows() -> Result {
    let list = windows_file("12 13 slow\n10 10.5 slow\n")?;
    // --of was refused with --windows, which gave one span per window.
    let text = merged(list.path(), (GroupBy::Caller, &["*fn_1002*"], false), None, false)?;
    assert!(text.starts_with("merged windows: 2 windows"), "{text}");
    let value: serde_json::Value =
        serde_json::from_str(&merged(list.path(), (GroupBy::Caller, &["*fn_1002*"], false), None, true)?)?;
    assert_eq!(value["samples"], 10, "{value:#}");
    assert_eq!(value["time_window"]["merged"]["windows"], 2, "{value:#}");
    Ok(())
}

#[test]
fn refuses_windows_that_keep_no_samples() {
    let list = windows_file("1 2 early\n").map_err(|error| error.to_string());
    let refused =
        list.map_err(Into::into).and_then(|list| merged(list.path(), (GroupBy::Function, &[], false), None, false));
    assert!(refused.is_err_and(|error| error.to_string().starts_with("no samples in the 1 window of ")));
}
