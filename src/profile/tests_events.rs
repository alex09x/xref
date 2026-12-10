/*
 * XRef — tests of a capture that sampled several events: records, columns, ratios, diff (#285)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::float_cmp)]

use super::cli::{GroupBy, ProfileCommand};
use super::codec::ProfileWriter;
use super::types::Record;
use sha2::{Digest, Sha256};

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

/// 50 cycles samples of period 100 and `misses` cache-misses samples of period 2; cache-misses
/// counted 60% of the time it was enabled.
fn recording(image: &crate::image::Image, misses: u64) -> Result<tempfile::NamedTempFile> {
    let mut header = super::tests::header();
    header.schema_version = 5;
    header.callchain = "none".into();
    header.image_sha256 = crate::trace_analysis::index::hex_bytes(&Sha256::digest(&image.data));
    let file = tempfile::NamedTempFile::new()?;
    let mut writer = ProfileWriter::new(file.reopen()?, &header)?;
    writer.write_record(&Record::Events(vec!["cycles".to_owned(), "cache-misses".to_owned()]))?;
    for _ in 0..50 {
        writer.write_record(&Record::Sample(super::tests::sample()))?;
    }
    for _ in 0..misses {
        let mut sample = super::tests::sample();
        sample.period = 2;
        writer.write_record(&Record::EventSample { event: 1, sample })?;
    }
    writer.write_record(&Record::EventTimes { event: 0, enabled_ns: 1_000, running_ns: 1_000 })?;
    writer.write_record(&Record::EventTimes { event: 1, enabled_ns: 1_000, running_ns: 600 })?;
    writer.finish(6_000_000_000, 0, false, "fixture", None, 0)?;
    Ok(file)
}

fn report(image: &crate::image::Image, path: &std::path::Path, by: GroupBy, json: bool) -> Result<String> {
    let mut output = Vec::new();
    let command = ProfileCommand::Report {
        profile: path.to_owned(),
        top: 30,
        by,
        json,
        folded: None,
        within: Vec::new(),
        window: None,
        merge_windows: false,
        by_label: false,
        of: Vec::new(),
        exclude: Vec::new(),
        share: super::cli::Share::Remaining,
        sort: None,
        depth: 2,
        time: super::cli::TimeArgs::default(),
    };
    super::offline_cli::run(image, path, command, &mut output)?;
    Ok(String::from_utf8(output)?)
}

#[test]
fn each_event_has_its_column_its_count_and_its_time() -> Result {
    let image = crate::image::Image::default();
    let file = recording(&image, 30)?;
    let json: serde_json::Value = serde_json::from_str(&report(&image, file.path(), GroupBy::Function, true)?)?;
    let events = &json["events"];
    assert_eq!(events["events"], serde_json::json!(["cycles", "cache-misses"]), "{events:#}");
    assert_eq!(events["samples"], serde_json::json!([50, 30]));
    assert_eq!(events["periods"], serde_json::json!([5000, 60]));
    assert_eq!(events["times"][1]["running_ns"], 600);
    // Every sample is in one function here: all of each event's samples, 60 misses over 5000 cycles.
    let row = &events["functions"][0];
    assert_eq!(row["cells"][1]["samples"], 30, "{row:#}");
    assert_eq!(row["cells"][1]["percent"], 100.0);
    assert_eq!(row["cache_misses_per_kilo_cycle"], 12.0, "{row:#}");
    assert!(row.get("instructions_per_cycle").is_none());
    // The leading event's report is as before.
    assert_eq!(json["samples"], 50);
    let text = report(&image, file.path(), GroupBy::Function, false)?;
    assert!(
        text.contains("event cache-misses: 30 samples, 60 counted, enabled 0.000 s, multiplexed: counted 60.0% of it"),
        "{text}"
    );
    assert!(text.contains("12.00 cache-miss/kcyc"), "{text}");
    let paths = report(&image, file.path(), GroupBy::CallerPath, false)?;
    assert!(paths.contains(" 100.00%  100.00%     12.00 cache-miss/kcyc  unknown:unknown"), "{paths}");
    Ok(())
}

#[test]
fn event_records_need_schema_five() -> Result {
    let header = super::tests::header();
    let mut writer = ProfileWriter::new(Vec::new(), &header)?;
    assert!(writer.write_record(&Record::Events(vec!["cycles".into(), "cache-misses".into()])).is_err());
    assert!(writer.write_record(&Record::EventSample { event: 1, sample: super::tests::sample() }).is_err());
    let mut header = header;
    header.schema_version = 5;
    let mut writer = ProfileWriter::new(Vec::new(), &header)?;
    assert!(writer.write_record(&Record::EventSample { event: 0, sample: super::tests::sample() }).is_err());
    assert!(writer.write_record(&Record::EventTimes { event: 1, enabled_ns: 5, running_ns: 9 }).is_err());
    Ok(())
}

#[test]
fn event_records_read_back_as_written() -> Result {
    let mut header = super::tests::header();
    header.schema_version = 5;
    let records = vec![
        Record::Events(vec!["cycles".into(), "cache-misses".into(), "instructions".into()]),
        Record::EventSample { event: 2, sample: super::tests::sample() },
        Record::EventTimes { event: 2, enabled_ns: 10, running_ns: 7 },
    ];
    let mut writer = ProfileWriter::new(Vec::new(), &header)?;
    for record in &records {
        writer.write_record(record)?;
    }
    let bytes = writer.finish(1, 0, false, "fixture", None, 0)?;
    let mut reader = super::codec::ProfileReader::new(std::io::Cursor::new(bytes))?;
    for record in records {
        assert_eq!(reader.read_record()?, Some(record));
    }
    Ok(())
}

#[test]
fn diff_compares_each_event_both_sampled() -> Result {
    let image = crate::image::Image::default();
    let (before, after) = (recording(&image, 30)?, recording(&image, 45)?);
    let mut output = Vec::new();
    let command = ProfileCommand::Diff {
        before: before.path().to_owned(),
        after: Some(after.path().to_owned()),
        other: None,
        top: 30,
        json: true,
        by: super::cli::DiffGroup::Function,
        min_delta: 0.0,
        exclude: Vec::new(),
        time: super::cli::TimeArgs::default(),
        before_from: None,
        before_to: None,
        windows_before: None,
        windows_after: None,
    };
    super::offline_cli::run(&image, before.path(), command, &mut output)?;
    let json: serde_json::Value = serde_json::from_slice(&output)?;
    assert!(json["events"]["cycles"]["rows"].is_array(), "{json:#}");
    assert!(json["events"]["cache-misses"]["rows"].is_array(), "{json:#}");
    Ok(())
}
