/*
 * XRef — tests of time windows on the recording's clock: `profile report --time-from/--time-to`,
 * `--windows`, `--log-pattern`, and `profile diff` of a window against the rest of the run
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */
use super::cli::{DiffGroup, GroupBy, ProfileCommand, TimeArgs};
use super::codec::ProfileWriter;
use super::types::{Mapping, Record};
use sha2::{Digest, Sha256};
use std::io::Write;

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

/// Two functions: `fn_1000` and `fn_1002`.
pub(super) fn image() -> crate::image::Image {
    let bytes = vec![0x90, 0xc3, 0x90, 0xc3];
    crate::image::Image {
        segments: vec![crate::image::Segment { va: 0x1000, offset: 0, size: bytes.len() }],
        functions: vec![0x1000..0x1002, 0x1002..0x1004],
        data: bytes,
        ..crate::image::Image::default()
    }
}

/// Sixty samples 100 ms apart from 10 s on the recording's clock: those from 12 s to before 13 s
/// in `fn_1002` (a slow block), the others in `fn_1000`.
pub(super) fn recording(image: &crate::image::Image) -> Result<tempfile::NamedTempFile> {
    let mut header = super::tests::header();
    header.image_sha256 = crate::trace_analysis::index::hex_bytes(&Sha256::digest(&image.data));
    header.callchain = "fp".into();
    let file = tempfile::NamedTempFile::new()?;
    let mut writer = ProfileWriter::new(file.reopen()?, &header)?;
    writer.write_record(&Record::Mapping(Mapping {
        timestamp_ns: 0,
        pid: header.pid,
        tid: header.pid,
        start: 0x1000,
        length: 4,
        file_offset: 0,
        device_major: u32::try_from(header.exe_device_major)?,
        device_minor: u32::try_from(header.exe_device_minor)?,
        inode: header.exe_inode,
        executable: true,
        sha256: None,
        path: "[caller-supplied target mapping]".into(),
    }))?;
    for index in 0..60 {
        let mut sample = super::tests::sample();
        sample.timestamp_ns = 10_000_000_000 + index * 100_000_000;
        sample.ip = if (20..30).contains(&index) { 0x1002 } else { 0x1000 };
        sample.callchain = Vec::new();
        writer.write_record(&Record::Sample(sample))?;
    }
    writer.finish(16_000_000_000, 0, false, "fixture", None, 0)?;
    Ok(file)
}

fn report(image: &crate::image::Image, path: &std::path::Path, time: TimeArgs, json: bool) -> Result<String> {
    let mut output = Vec::new();
    let command = ProfileCommand::Report {
        profile: path.to_owned(),
        top: 30,
        by: GroupBy::Function,
        json,
        folded: None,
        within: Vec::new(),
        window: None,
        merge_windows: false,
        by_label: false,
        time,
        of: Vec::new(),
        exclude: Vec::new(),
        share: super::cli::Share::Remaining,
        sort: None,
        depth: 2,
    };
    super::offline_cli::run(image, path, command, &mut output)?;
    Ok(String::from_utf8(output)?)
}

fn diff(image: &crate::image::Image, path: &std::path::Path, time: TimeArgs, json: bool) -> Result<String> {
    diff_with(image, path, time, (None, None), json)
}

fn diff_with(
    image: &crate::image::Image,
    path: &std::path::Path,
    time: TimeArgs,
    base: (Option<u64>, Option<u64>),
    json: bool,
) -> Result<String> {
    let mut output = Vec::new();
    let command = ProfileCommand::Diff {
        before: path.to_owned(),
        after: None,
        other: None,
        top: 30,
        json,
        by: DiffGroup::Function,
        min_delta: 0.0,
        exclude: Vec::new(),
        time,
        before_from: base.0,
        before_to: base.1,
        windows_before: None,
        windows_after: None,
    };
    super::offline_cli::run(image, path, command, &mut output)?;
    Ok(String::from_utf8(output)?)
}

fn clock(from: u64, to: u64) -> TimeArgs {
    TimeArgs { time_from: Some(from * 1_000_000_000), time_to: Some(to * 1_000_000_000), ..TimeArgs::default() }
}

pub(super) fn windows_file(text: &str) -> Result<tempfile::NamedTempFile> {
    let mut file = tempfile::NamedTempFile::new()?;
    file.write_all(text.as_bytes())?;
    Ok(file)
}

#[test]
fn keeps_the_samples_between_two_times_on_the_recording_clock() -> Result {
    let image = image();
    let file = recording(&image)?;
    let text = report(&image, file.path(), clock(12, 13), false)?;
    assert!(text.starts_with("10 samples"), "{text}");
    assert!(
        text.contains(
            "time window: 12.000000 s to 13.000000 s on the recording clock, 2.000 s to 3.000 s of 5.900 s from the \
             first sample; 20 samples before it and 30 after left out, 0 lost in it"
        ),
        "{text}"
    );
    assert!(text.contains("100.00% self  100.00% total         10 target:fn_1002"), "{text}");
    // A window before the first sample keeps none; the error gives the samples' own span to compare.
    let empty = report(&image, file.path(), clock(1, 2), false).map_err(|error| error.to_string());
    let expected = "no samples between 1.000000 s and 2.000000 s on the recording clock; its samples run from \
                    10.000000 s to 15.900000 s";
    assert!(empty.as_ref().is_err_and(|error| error == expected), "{empty:?}");
    let alone = diff(&image, file.path(), clock(1, 2), false).map_err(|error| error.to_string());
    assert!(alone.as_ref().is_err_and(|error| error == expected), "{alone:?}");
    Ok(())
}

#[test]
fn reports_each_window_of_a_list_from_one_pass() -> Result {
    let image = image();
    let file = recording(&image)?;
    let list = windows_file("# slow blocks\n12 13 block 7\n\n10 10.5\n")?;
    let time = || TimeArgs { windows: Some(list.path().to_owned()), ..TimeArgs::default() };
    let text = report(&image, file.path(), time(), false)?;
    let second = text.find("--- window 2 of 2 ---").ok_or("no second window")?;
    let (first, second) = text.split_at(second);
    assert!(first.starts_with("--- window 1 of 2 ---\n10 samples"), "{text}");
    assert!(first.contains("time window block 7: 12.000000 s to 13.000000 s"), "{text}");
    assert!(second.contains("\n5 samples") && second.contains("time window: 10.000000 s to 10.500000 s"), "{text}");
    let value: serde_json::Value = serde_json::from_str(&report(&image, file.path(), time(), true)?)?;
    assert_eq!((&value["windows"][0]["samples"], &value["windows"][1]["samples"]), (&10.into(), &5.into()));
    assert_eq!(value["windows"][0]["time_window"]["label"], "block 7");
    assert_eq!(value["windows"][0]["time_window"]["from_clock_ns"], 12_000_000_000_u64);
    Ok(())
}

#[test]
fn takes_the_windows_from_log_lines() -> Result {
    let image = image();
    let file = recording(&image)?;
    let log = windows_file(
        "[x] slow step name=7 id=1 end_ns=13000000000 took_ms=1000\nan other line\n\
         [y] slow step name=8 id=2 end_ns=15000000000 took_ms=500\n",
    )?;
    let time = TimeArgs {
        windows: Some(log.path().to_owned()),
        log_pattern: Some("slow step name={label} end_ns={end_ns} took_ms={duration_ms}".into()),
        ..TimeArgs::default()
    };
    let text = report(&image, file.path(), time, false)?;
    assert!(text.contains("time window 7: 12.000000 s to 13.000000 s on the recording clock"), "{text}");
    assert!(text.contains("time window 8: 14.500000 s to 15.000000 s on the recording clock"), "{text}");
    let unmatched = TimeArgs {
        windows: Some(log.path().to_owned()),
        log_pattern: Some("slow query ms={duration_ms} end_ns={end_ns}".into()),
        ..TimeArgs::default()
    };
    let refused = report(&image, file.path(), unmatched, false).map_err(|error| error.to_string());
    assert!(refused.is_err_and(|error| error.contains("no line matches the --log-pattern")));
    Ok(())
}

#[test]
fn compares_a_window_with_the_rest_of_the_run() -> Result {
    let image = image();
    let file = recording(&image)?;
    let text = diff(&image, file.path(), clock(12, 13), false)?;
    assert!(text.starts_with("after: time window: 12.000000 s to 13.000000 s on the recording clock"), "{text}");
    assert!(
        text.contains(
            "before: rest of the run: 5.900 s from the first sample outside 1 window; 10 samples in them left out"
        ),
        "{text}"
    );
    assert!(text.contains("+100.00%  0.00% -> 100.00%  target:fn_1002 [same_image]"), "{text}");
    assert!(text.contains("-100.00%  100.00% -> 0.00%  target:fn_1000 [same_image]"), "{text}");
    let value: serde_json::Value = serde_json::from_str(&diff(&image, file.path(), clock(12, 13), true)?)?;
    assert_eq!(value["rows"].as_array().map(Vec::len), Some(2));
    assert_eq!(value["before_window"]["rest"]["samples_in_windows"], 10);
    // Against another window of the run: both hold only fn_1000 before 12 s.
    let same = diff_with(&image, file.path(), clock(10, 11), (Some(11_000_000_000), Some(12_000_000_000)), false)?;
    assert!(same.contains("before: time window: 11.000000 s to 12.000000 s"), "{same}");
    assert!(same.contains("+0.00%  100.00% -> 100.00% target:fn_1000"), "{same}");
    // A list compares each window with what is outside all of them.
    let list = windows_file("12 13 slow\n15 15.5 tail\n")?;
    let listed = TimeArgs { windows: Some(list.path().to_owned()), ..TimeArgs::default() };
    let value: serde_json::Value = serde_json::from_str(&diff(&image, file.path(), listed, true)?)?;
    assert_eq!(value["windows"].as_array().map(Vec::len), Some(2));
    assert_eq!(value["windows"][1]["before_window"]["rest"]["samples_in_windows"], 15);
    let alone = diff(&image, file.path(), TimeArgs::default(), false).map_err(|error| error.to_string());
    assert!(alone.is_err_and(|error| error.contains("with one recording, give the windows")));
    Ok(())
}
