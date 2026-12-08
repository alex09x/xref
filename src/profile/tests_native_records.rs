/*
 * XRef — tests of the native perf.data record import: losses, and the time windows it keeps
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */
use super::codec::{ProfileReader, ProfileWriter};
use super::import_native_records::NativeState;
use super::types::{Header, Record};
use linux_perf_data::linux_perf_event_reader::{
    BranchSampleFormat, Endianness, RawData, RawEventRecord, ReadFormat, RecordIdParseInfo, RecordParseInfo,
    RecordType, SampleFormat,
};
use std::collections::HashMap;

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

fn header() -> Header {
    Header {
        schema_version: 1,
        image_sha256: "ab".repeat(32),
        process_exe_sha256: None,
        binary_match: "caller_supplied_base_unverified".into(),
        pie_slide: 0,
        exe_device_major: 0,
        exe_device_minor: 0,
        exe_inode: 1,
        pid: 42,
        starttime_ticks: 0,
        event: "perf_data:test".into(),
        frequency_hz: None,
        period: None,
        callchain: "none".into(),
        started_monotonic_ns: 0,
        trigger_static_va: None,
        trigger_window_ns: None,
        kept_spans: None,
    }
}

fn info() -> RecordParseInfo {
    RecordParseInfo {
        endian: Endianness::LittleEndian,
        sample_format: SampleFormat::TID | SampleFormat::TIME,
        branch_sample_format: BranchSampleFormat::empty(),
        read_format: ReadFormat::empty(),
        common_data_offset_from_end: Some(16),
        sample_regs_user: 0,
        user_regs_count: 0,
        sample_regs_intr: 0,
        intr_regs_count: 0,
        id_parse_info: RecordIdParseInfo {
            nonsample_record_id_offset_from_end: None,
            sample_record_id_offset_from_start: None,
        },
        nonsample_record_time_offset_from_end: Some(8),
        sample_record_time_offset_from_start: Some(8),
    }
}

/// A loss record of `kind` counting `count` samples of thread 43 of process 42 at `time`.
fn lost(kind: RecordType, count: u64, time: u64) -> Vec<u8> {
    let mut bytes = Vec::new();
    if kind == RecordType::LOST {
        bytes.extend_from_slice(&7_u64.to_le_bytes());
    }
    bytes.extend_from_slice(&count.to_le_bytes());
    bytes.extend_from_slice(&42_u32.to_le_bytes());
    bytes.extend_from_slice(&43_u32.to_le_bytes());
    bytes.extend_from_slice(&time.to_le_bytes());
    bytes
}

/// The losses at 123 (`LOST`, 9) and 124 (`LOST_SAMPLES`, 11) through a state keeping `state`.
fn import(mut state: NativeState) -> Result<ProfileReader<std::io::Cursor<Vec<u8>>>> {
    let mut writer = ProfileWriter::new(Vec::new(), &header())?;
    for (kind, count, time) in [(RecordType::LOST, 9, 123), (RecordType::LOST_SAMPLES, 11, 124)] {
        let bytes = lost(kind, count, time);
        let raw = RawEventRecord::new(kind, 0, RawData::from(bytes.as_slice()), info());
        assert!(state.record(&raw, &mut writer)?);
    }
    let encoded = writer.finish(124, 0, true, "fixture", None, 0)?;
    Ok(ProfileReader::new(std::io::Cursor::new(encoded))?)
}

#[test]
fn preserves_native_lost_record_with_sample_identity() -> Result {
    let mut reader = import(NativeState::new(42, String::new(), 0, "none", HashMap::new()))?;
    assert!(matches!(reader.read_record()?, Some(Record::Lost { timestamp_ns: 123, tid: 43, count: 9 })));
    assert!(matches!(reader.read_record()?, Some(Record::Lost { timestamp_ns: 124, tid: 43, count: 11 })));
    assert!(matches!(reader.read_record()?, Some(Record::End(footer)) if footer.lost == 20));
    Ok(())
}

#[test]
fn keeps_only_the_losses_within_the_time_windows() -> Result {
    let mut state = NativeState::new(42, String::new(), 0, "none", HashMap::new());
    let cut = super::import_cut::CutArgs {
        time_from: Some(100),
        time_to: Some(124),
        max_samples: super::import_cut::MAX_SAMPLES,
        ..super::import_cut::CutArgs::default()
    };
    state.admission = cut.admission()?;
    let mut reader = import(state)?;
    assert!(matches!(reader.read_record()?, Some(Record::Lost { timestamp_ns: 123, count: 9, .. })));
    assert!(matches!(reader.read_record()?, Some(Record::End(footer)) if footer.lost == 9));
    Ok(())
}
