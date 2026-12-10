/*
 * XRef — tests of profile diff --other when a hot function is removed and an unrelated one added:
 * no rename by a weak code match (#344)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::float_cmp)]

use super::cli::{DiffGroup, ProfileCommand, TimeArgs};
use super::codec::ProfileWriter;
use super::types::{Mapping, Record};
use crate::image::Image;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::process::Command;

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

/// `tests/fixtures/replaced.c` built (not position-independent) with `flags` into `dir/name`.
fn build(dir: &Path, name: &str, flags: &[&str]) -> Result<PathBuf> {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/replaced.c");
    let program = dir.join(name);
    let status =
        Command::new("cc").args(["-O2", "-g", "-no-pie"]).args(flags).arg(&source).arg("-o").arg(&program).status()?;
    assert!(status.success(), "failed to compile {name}");
    Ok(program)
}

fn address(image: &Image, name: &str) -> u64 {
    image.symbols.iter().find(|(_, symbol)| symbol.as_str() == name).map(|(address, _)| *address).expect(name)
}

/// Forty samples of `image`: thirty in `hot`, ten in `steady_work`.
fn recording(dir: &Path, name: &str, image: &Image, hot: &str) -> Result<PathBuf> {
    recording_of(dir, name, image, &[(hot, 30), ("steady_work", 10)])
}

/// Samples of `image`: `count` in each named function.
fn recording_of(dir: &Path, name: &str, image: &Image, functions: &[(&str, usize)]) -> Result<PathBuf> {
    let mut header = super::tests::header();
    header.image_sha256 = crate::trace_analysis::index::hex_bytes(&Sha256::digest(&image.data));
    header.callchain = "none".into();
    let path = dir.join(name);
    let mut writer = ProfileWriter::new(std::fs::File::create(&path)?, &header)?;
    writer.write_record(&Record::Mapping(Mapping {
        timestamp_ns: 0,
        pid: header.pid,
        tid: header.pid,
        start: 0,
        length: u64::MAX,
        file_offset: 0,
        device_major: u32::try_from(header.exe_device_major)?,
        device_minor: u32::try_from(header.exe_device_minor)?,
        inode: header.exe_inode,
        executable: true,
        sha256: None,
        path: "[caller-supplied target mapping]".into(),
    }))?;
    for &(function, count) in functions {
        for _ in 0..count {
            let mut sample = super::tests::sample();
            sample.ip = address(image, function);
            sample.callchain = Vec::new();
            writer.write_record(&Record::Sample(sample))?;
        }
    }
    writer.finish(1_000_000_000, 0, false, "fixture", None, 0)?;
    Ok(path)
}

/// `profile diff BEFORE AFTER --other AFTER_PROGRAM`, as text or JSON.
fn diff(before_image: &Image, before: &Path, after: &Path, after_program: &Path, json: bool) -> Result<String> {
    let mut output = Vec::new();
    let command = ProfileCommand::Diff {
        before: before.to_path_buf(),
        after: Some(after.to_path_buf()),
        other: Some(after_program.to_path_buf()),
        top: 30,
        json,
        by: DiffGroup::Function,
        min_delta: 0.0,
        exclude: Vec::new(),
        time: TimeArgs::default(),
        before_from: None,
        before_to: None,
        windows_before: None,
        windows_after: None,
    };
    super::offline_cli::run(before_image, before, command, &mut output)?;
    Ok(String::from_utf8(output)?)
}

#[test]
fn a_removed_function_is_gone_and_the_new_one_new_unless_the_code_matches() -> Result {
    let dir = tempfile::tempdir()?;
    let before_program = build(dir.path(), "before", &[])?;
    let after_program = build(dir.path(), "after", &["-DREPLACED"])?;
    let (before_image, after_image) =
        (Image::load_for_profile(&before_program)?, Image::load_for_profile(&after_program)?);
    // The code matcher on its own offers new_method for old_clone on one shared constant.
    let old_clone = address(&before_image, "old_clone");
    let offered = crate::matching::match_many(
        &before_image,
        &after_image,
        &[format!("{old_clone:#x}")],
        crate::matching::MatchOptions::default(),
    )?;
    let candidate = offered.first().and_then(|report| report.selected.as_ref()).ok_or("the matcher offers none")?;
    assert_eq!(candidate.range.start, address(&after_image, "new_method"), "{}", candidate.info);
    assert!(candidate.score < 100, "a strong match: {}", candidate.info);
    let before = recording(dir.path(), "before.xprof", &before_image, "old_clone")?;
    let after = recording(dir.path(), "after.xprof", &after_image, "new_method")?;
    let run = |json: bool| diff(&before_image, &before, &after, &after_program, json);
    let json: serde_json::Value = serde_json::from_str(&run(true)?)?;
    let rows = json["rows"].as_array().ok_or("no rows")?;
    let find = |field: &str, label: &str| rows.iter().find(|row| row[field] == label).cloned();
    let gone = find("before_label", "target:old_clone").ok_or_else(|| format!("no old_clone row: {json:#}"))?;
    assert_eq!(gone["pairing"], "only_before", "{json:#}");
    assert!(gone["after_label"].is_null() && gone.get("score").is_none(), "{gone:#}");
    assert_eq!((gone["before_percent"].as_f64(), gone["after_percent"].as_f64()), (Some(75.0), Some(0.0)));
    assert_eq!(gone["delta_percent"], -75.0, "{gone:#}");
    let new = find("after_label", "target:new_method").ok_or_else(|| format!("no new_method row: {json:#}"))?;
    assert_eq!(new["pairing"], "only_after", "{json:#}");
    assert_eq!(new["delta_percent"], 75.0, "{new:#}");
    // Pairing by name stays as it was.
    let steady = find("before_label", "target:steady_work").ok_or_else(|| format!("no steady_work: {json:#}"))?;
    assert_eq!(steady["pairing"], "by_name", "{json:#}");
    let text = run(false)?;
    assert!(text.contains("target:old_clone -> - [only_before]"), "{text}");
    assert!(!text.contains("old_clone -> target:new_method"), "{text}");
    Ok(())
}

#[test]
fn a_code_match_does_not_pair_two_functions_their_symbols_name_differently() -> Result {
    let dir = tempfile::tempdir()?;
    let before_program = build(dir.path(), "before", &[])?;
    let after_program = build(dir.path(), "after", &["-DREPLACED"])?;
    let (before_image, after_image) =
        (Image::load_for_profile(&before_program)?, Image::load_for_profile(&after_program)?);
    // Two shared 64-bit constants: the matcher on its own offers new_handler for old_copy, above
    // the score that pairs stripped functions.
    let old_copy = address(&before_image, "old_copy");
    let offered = crate::matching::match_many(
        &before_image,
        &after_image,
        &[format!("{old_copy:#x}")],
        crate::matching::MatchOptions::default(),
    )?;
    let report = offered.first().ok_or("no report")?;
    let candidate = report.selected.as_ref().ok_or("the matcher offers none")?;
    assert_eq!(candidate.range.start, address(&after_image, "new_handler"), "{}", candidate.info);
    assert!(candidate.score >= 100 && !report.ambiguous, "a weak match: {}", candidate.info);
    let before = recording_of(dir.path(), "before.xprof", &before_image, &[("old_copy", 30), ("steady_work", 10)])?;
    let after = recording_of(dir.path(), "after.xprof", &after_image, &[("new_handler", 30), ("steady_work", 10)])?;
    let json: serde_json::Value = serde_json::from_str(&diff(&before_image, &before, &after, &after_program, true)?)?;
    let rows = json["rows"].as_array().ok_or("no rows")?;
    let find = |field: &str, label: &str| rows.iter().find(|row| row[field] == label).cloned();
    let gone = find("before_label", "target:old_copy").ok_or_else(|| format!("no old_copy row: {json:#}"))?;
    assert_eq!(gone["pairing"], "only_before", "{json:#}");
    assert!(gone["after_label"].is_null() && gone.get("score").is_none(), "{gone:#}");
    let new = find("after_label", "target:new_handler").ok_or_else(|| format!("no new_handler row: {json:#}"))?;
    assert_eq!(new["pairing"], "only_after", "{json:#}");
    Ok(())
}

#[test]
fn the_own_name_is_the_last_path_segment_outside_generic_arguments() {
    use super::diff::{last_segment, without_suffix};
    assert_eq!(without_suffix(last_segment("<app::Executor>::book_for_asset.15569")), "book_for_asset");
    assert_eq!(without_suffix("lookup.llvm.4211"), "lookup");
    assert_eq!(without_suffix("parse.cold"), "parse");
    assert_eq!(without_suffix("{closure#0}"), "{closure#0}");
    assert_eq!(last_segment("<app::store::Table as core::clone::Clone>::clone"), "clone");
    assert_eq!(last_segment("<app::store::Table>::remove_rows"), "remove_rows");
    assert_eq!(last_segment("<fn() -> u8 as a::Trait>::call"), "call");
    assert_eq!(last_segment("std::rt::lang_start::<()>::{closure#0}"), "{closure#0}");
    assert_eq!(last_segment("steady_work"), "steady_work");
}
