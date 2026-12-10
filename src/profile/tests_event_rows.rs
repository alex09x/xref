/*
 * XRef — tests of a capture of several events: every report row kind counts each event, and a
 * diff over matched windows compares each event (#345, #346)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::float_cmp)]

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

/// Sixty samples of each of cycles (period 100), cache-misses (period 2) and instructions (period
/// 300), 100 ms apart from 10 s on the recording's clock. Those from 12 s to before 13 s are in
/// `fn_1002`, called from `fn_1000`; the others in `fn_1000`. Cache misses fall only in `fn_1002`.
pub(super) fn recording(image: &crate::image::Image) -> Result<tempfile::NamedTempFile> {
    let mut header = super::tests::header();
    header.schema_version = 5;
    header.image_sha256 = crate::trace_analysis::index::hex_bytes(&Sha256::digest(&image.data));
    header.callchain = "fp".into();
    let file = tempfile::NamedTempFile::new()?;
    let mut writer = ProfileWriter::new(file.reopen()?, &header)?;
    writer.write_record(&Record::Events(vec!["cycles".into(), "cache-misses".into(), "instructions".into()]))?;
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
        let slow = (20..30).contains(&index);
        let mut sample = super::tests::sample();
        sample.timestamp_ns = 10_000_000_000 + index * 100_000_000;
        sample.ip = if slow { 0x1002 } else { 0x1000 };
        sample.callchain = if slow { vec![0x1002, 0x1001] } else { Vec::new() };
        writer.write_record(&Record::Sample(sample.clone()))?;
        if slow {
            let mut miss = sample.clone();
            miss.period = 2;
            writer.write_record(&Record::EventSample { event: 1, sample: miss })?;
        }
        let mut instructions = sample;
        instructions.period = 300;
        writer.write_record(&Record::EventSample { event: 2, sample: instructions })?;
    }
    writer.finish(16_000_000_000, 0, false, "fixture", None, 0)?;
    Ok(file)
}

fn report(image: &crate::image::Image, path: &std::path::Path, by: GroupBy, of: &[&str]) -> Result<serde_json::Value> {
    let mut output = Vec::new();
    let command = ProfileCommand::Report {
        profile: path.to_owned(),
        top: 30,
        by,
        json: true,
        folded: None,
        within: Vec::new(),
        window: None,
        merge_windows: false,
        by_label: false,
        of: of.iter().map(|name| (*name).to_owned()).collect(),
        exclude: Vec::new(),
        share: super::cli::Share::Remaining,
        sort: None,
        depth: 2,
        time: TimeArgs::default(),
    };
    super::offline_cli::run(image, path, command, &mut output)?;
    Ok(serde_json::from_slice(&output)?)
}

/// The per-event block of a row: the events in order, each with self and total counts.
fn check_block(counts: &serde_json::Value, ratios: &serde_json::Value, context: &serde_json::Value) {
    let events: Vec<&str> = counts.as_array().unwrap().iter().map(|e| e["event"].as_str().unwrap()).collect();
    assert_eq!(events, ["cycles", "cache-misses", "instructions"], "{context:#}");
    for event in counts.as_array().unwrap() {
        for field in ["self_samples", "total_samples", "self_period", "total_period"] {
            assert!(event[field].is_u64(), "{field}: {context:#}");
        }
        assert!(event["self_percent"].is_f64() && event["total_percent"].is_f64(), "{context:#}");
    }
    // 10 cycles samples (period 100), 10 misses (period 2), 10 instructions (period 300).
    let total = |index: usize, field: &str| counts[index][field].as_u64().unwrap();
    assert_eq!((total(0, "total_samples"), total(0, "total_period")), (10, 1000), "{context:#}");
    assert_eq!((total(1, "total_samples"), total(1, "total_period")), (10, 20), "{context:#}");
    assert_eq!(total(2, "total_period"), 3000, "{context:#}");
    assert_eq!(counts[1]["total_percent"], 100.0, "{context:#}");
    assert_eq!(ratios["total"]["cache_misses_per_kilo_cycle"], 20.0, "{context:#}");
    assert_eq!(ratios["total"]["instructions_per_cycle"], 3.0, "{context:#}");
    assert!(ratios["self"].is_object(), "{context:#}");
}

#[test]
fn every_row_kind_counts_each_event_with_periods_and_ratios() -> Result {
    let image = image();
    let file = recording(&image)?;
    for by in [GroupBy::Line, GroupBy::Caller] {
        let json = report(&image, file.path(), by, &["fn_1002"])?;
        let rows = json["rows"].as_array().ok_or("no rows")?;
        assert!(!rows.is_empty(), "{json:#}");
        let row = &rows[0];
        // The existing share of each further event stays.
        assert_eq!(row["events"]["cache-misses"], 100.0, "{row:#}");
        check_block(&row["event_counts"], &row["ratios"], row);
        // FN is the innermost frame of every sample through it: self is all of it.
        assert_eq!(row["event_counts"][0]["self_samples"], 10, "{row:#}");
    }
    let json = report(&image, file.path(), GroupBy::Callsite, &["fn_1002"])?;
    let row = &json["rows"][0];
    // The further events' cells carry their counted periods.
    assert_eq!(row["events"][0]["period"], 20, "{row:#}");
    assert_eq!(row["events"][1]["period"], 3000, "{row:#}");
    check_block(&row["event_counts"], &row["ratios"], row);
    Ok(())
}

#[test]
fn matched_windows_diff_compares_each_event() -> Result {
    let image = image();
    let (before, after) = (recording(&image)?, recording(&image)?);
    let mut log = tempfile::NamedTempFile::new()?;
    log.write_all(b"12 13 block-7\n14 14.5 block-8\n")?;
    let run = |json: bool| -> Result<Vec<u8>> {
        let mut output = Vec::new();
        let command = ProfileCommand::Diff {
            before: before.path().to_owned(),
            after: Some(after.path().to_owned()),
            other: None,
            top: 30,
            json,
            by: DiffGroup::Function,
            min_delta: 0.0,
            exclude: Vec::new(),
            time: TimeArgs::default(),
            before_from: None,
            before_to: None,
            windows_before: Some(log.path().to_owned()),
            windows_after: Some(log.path().to_owned()),
        };
        super::offline_cli::run(&image, before.path(), command, &mut output)?;
        Ok(output)
    };
    let json: serde_json::Value = serde_json::from_slice(&run(true)?)?;
    assert_eq!(json["matched_windows"]["labels"], 2, "{json:#}");
    for event in ["cycles", "cache-misses", "instructions"] {
        assert!(json["events"][event]["rows"].is_array(), "{event}: {json:#}");
    }
    // Over the windows, cache misses are only those of the slow block: all in fn_1002.
    let misses = json["events"]["cache-misses"]["rows"].as_array().ok_or("no rows")?;
    let slow = misses.iter().find(|row| row["before_label"] == "target:fn_1002").ok_or("no fn_1002 row")?;
    assert_eq!(slow["before_percent"], 100.0, "{json:#}");
    let text = String::from_utf8(run(false)?)?;
    assert!(text.starts_with("matched windows: 2 labels inside both recordings"), "{text}");
    for event in ["cycles", "cache-misses", "instructions"] {
        assert!(text.contains(&format!("event {event}:\n")), "{event}: {text}");
    }
    Ok(())
}
