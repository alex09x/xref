/*
 * XRef — streaming profile analysis
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */
use super::{
    aggregate::{Aggregate, Frame, Limits},
    codec::ProfileReader,
    resolve::{MappingIndex, Module},
    time_range::TimeRange,
    timeline::Timeline,
    types::{Footer, Header, Mapping, Record, Sample},
    unwind::Unwinder,
};
use crate::image::Image;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    io::{Read, Seek, SeekFrom},
};

const MAX_MAPPINGS: usize = 65_536;
const CONTEXT_MAX: u64 = u64::MAX - 4095;
pub(super) const CONTEXT_KERNEL: u64 = (-128_i64).cast_unsigned();
const CONTEXT_USER: u64 = (-512_i64).cast_unsigned();
const CONTEXT_GUEST_KERNEL: u64 = (-2176_i64).cast_unsigned();
const CONTEXT_GUEST_USER: u64 = (-2560_i64).cast_unsigned();

pub struct Analysis {
    pub header: Header,
    pub footer: Footer,
    pub aggregate: Aggregate,
    /// PT instruction counts are never added to hardware sample counts.
    pub pt_aggregate: Option<Aggregate>,
    pub pt_ignored: u64,
    pub pt_unresolved: u64,
    pub modules: Vec<Module>,
    pub ignored_samples: u64,
    pub unresolved_frames: u64,
    pub warnings: BTreeSet<String>,
    /// What a reader should know about the samples (a wrong base, library leaves under frame pointers).
    pub notes: Vec<String>,
    /// The span kept by a time selection, when given.
    pub time_window: Option<super::time_range::TimeWindow>,
    /// The events after the first of a capture that sampled several, each with its own counts (read
    /// for the whole recording only).
    pub events: Vec<EventPart>,
    /// How long each event's samplers were enabled and counting, when the capture recorded it.
    pub event_times: Vec<EventTime>,
    /// Samples `--exclude` dropped (counted in neither `aggregate` nor `ignored_samples`).
    pub excluded_samples: u64,
    /// The counts of `--of FN`, when asked for.
    pub focus: Option<super::focus::Focus>,
    /// Shares are of every sample read, the excluded ones too (`--share total`).
    pub share_total: bool,
}

/// A further event of a capture that sampled several.
pub struct EventPart {
    pub name: String,
    pub aggregate: Aggregate,
    pub focus: Option<super::focus::Focus>,
    /// The event's samples `--exclude` dropped, those ignored and its unresolved frames, as the
    /// leading event's are kept in `Analysis` (`--sort` makes this event lead).
    pub excluded: u64,
    pub ignored: u64,
    pub unresolved: u64,
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct EventTime {
    pub event: String,
    pub enabled_ns: u64,
    pub running_ns: u64,
}

impl Analysis {
    /// The samples shares are of: those kept, or with `--share total` the excluded ones too.
    pub const fn share_base(&self) -> u64 {
        if self.share_total {
            self.aggregate.samples.saturating_add(self.excluded_samples)
        } else {
            self.aggregate.samples
        }
    }
}

impl EventTime {
    /// The event shared the PMU and was counted only part of the time it was enabled.
    pub const fn multiplexed(&self) -> bool {
        self.running_ns < self.enabled_ns
    }
}

/// Two passes preserve mapping timestamps even when rings are drained out of
/// order. A malformed/truncated file never yields a complete report.
pub fn analyze<R: Read + Seek>(input: &mut R, image: &Image, within: &BTreeSet<u64>) -> Result<Analysis, String> {
    analyze_windows(input, image, within, None, false)
}

/// Analyze a selected trigger window or the union of all recorded windows.
pub fn analyze_windows<R: Read + Seek>(
    input: &mut R,
    image: &Image,
    within: &BTreeSet<u64>,
    selected: Option<usize>,
    require_windows: bool,
) -> Result<Analysis, String> {
    analyze_selected(input, image, within, selected, require_windows, None, &super::focus::SampleOptions::default())
}

/// Analyze a trigger window, the union of windows, or the samples of a time range; a range with
/// no samples in it is refused.
pub fn analyze_selected<R: Read + Seek>(
    input: &mut R,
    image: &Image,
    within: &BTreeSet<u64>,
    selected: Option<usize>,
    require_windows: bool,
    time: Option<TimeRange>,
    options: &super::focus::SampleOptions,
) -> Result<Analysis, String> {
    let ranges: Vec<TimeRange> = time.into_iter().collect();
    let analysis = analyze_parts(input, image, within, (selected, require_windows), &ranges, false, options)?
        .pop()
        .ok_or("the recording was not analyzed")?;
    if let Some(window) = &analysis.time_window
        && analysis.aggregate.samples == 0
        && analysis.ignored_samples == 0
    {
        return Err(window.empty());
    }
    Ok(analysis)
}

/// One part of the recording read in the pass, with its own counts.
struct Part {
    aggregate: Aggregate,
    warnings: BTreeSet<String>,
    ignored: u64,
    unresolved: u64,
    /// Samples `--exclude` dropped.
    excluded: u64,
    focus: super::focus::Focus,
}

impl Part {
    fn new(aggregate: Aggregate, warnings: BTreeSet<String>) -> Self {
        Self { aggregate, warnings, ignored: 0, unresolved: 0, excluded: 0, focus: super::focus::Focus::default() }
    }
}

/// Analyze each time range of `ranges`, then with `rest` the samples outside all of them, in
/// one pass; without either, the whole recording or the trigger windows `trigger` selects
/// (a window number, and whether windows are required). A range may keep no samples.
pub fn analyze_parts<R: Read + Seek>(
    input: &mut R,
    image: &Image,
    within: &BTreeSet<u64>,
    trigger: (Option<usize>, bool),
    ranges: &[TimeRange],
    rest: bool,
    options: &super::focus::SampleOptions,
) -> Result<Vec<Analysis>, String> {
    analyze_by(input, image, within, trigger, Select::Parts { ranges, rest }, options)
}

/// Analyze the windows `ranges` read as one, or with `by_label` one analysis per label, in one
/// pass (`profile report --windows --merge-windows`, #368).
pub fn analyze_merged<R: Read + Seek>(
    input: &mut R,
    image: &Image,
    within: &BTreeSet<u64>,
    ranges: &[TimeRange],
    by_label: bool,
    options: &super::focus::SampleOptions,
) -> Result<Vec<Analysis>, String> {
    analyze_by(input, image, within, (None, false), Select::Merged { ranges, by_label }, options)
}

/// How a pass splits the samples by time.
#[derive(Clone, Copy)]
enum Select<'a> {
    /// Each window apart, and with `rest` the samples outside all of them.
    Parts { ranges: &'a [TimeRange], rest: bool },
    /// The windows as one, or one per label.
    Merged { ranges: &'a [TimeRange], by_label: bool },
}

#[allow(clippy::too_many_lines)] // Both event streams share one bounded analysis pass.
fn analyze_by<R: Read + Seek>(
    input: &mut R,
    image: &Image,
    within: &BTreeSet<u64>,
    trigger: (Option<usize>, bool),
    select: Select<'_>,
    options: &super::focus::SampleOptions,
) -> Result<Vec<Analysis>, String> {
    let (selected, require_windows) = trigger;
    let by_time = match select {
        Select::Parts { ranges, rest } => !ranges.is_empty() || rest,
        Select::Merged { .. } => true,
    };
    input.seek(SeekFrom::Start(0)).map_err(|error| error.to_string())?;
    let (header, footer, mappings, maps_truncated, mut windows, sample_span, (event_names, times)) =
        read_metadata(input)?;
    if windows.is_empty()
        && let (Some(trigger), Some(width)) = (footer.trigger_timestamp_ns, header.trigger_window_ns)
    {
        let begin = trigger.saturating_sub(width / 2);
        let end = trigger
            .checked_add(width - width / 2)
            .and_then(|value| value.checked_add(1))
            .ok_or("trigger window timestamp overflow")?;
        windows.push(super::windowing::Window { trigger_ns: begin, end_ns: end });
    }
    if windows.is_empty() && (selected.is_some() || require_windows) {
        return Err("profile has no trigger windows".into());
    }
    if by_time && !super::hints::cpu_samples(&header.event) {
        return Err(format!("a time selection reads CPU samples; a {} recording is reported whole", header.event));
    }
    // Checked after a window written before schema 3 is rebuilt from the header and footer.
    if by_time && !windows.is_empty() {
        return Err("this recording keeps trigger windows: select one with --window instead of by time".into());
    }
    let window_index = super::windowing::WindowIndex::new(&windows, selected)?;
    let mut timeline = by_time
        .then(|| match select {
            Select::Parts { ranges, rest } => Timeline::new(ranges, rest, sample_span),
            Select::Merged { ranges, by_label } => Timeline::merged(ranges, by_label, sample_span),
        })
        .transpose()?;
    let hash = crate::trace_analysis::index::hex_bytes(&Sha256::digest(&image.data));
    if hash != header.image_sha256 {
        return Err(format!(
            "profile image SHA-256 does not match --bin: the profile was recorded against {}, -b is {}",
            header.image_sha256, hash
        ));
    }
    let index = MappingIndex::new(mappings, &header);
    let unwinders =
        if header.callchain == "dwarf" { index.unwinders(image, &header) } else { std::collections::BTreeMap::new() };
    input.seek(SeekFrom::Start(0)).map_err(|error| error.to_string())?;
    let mut reader = ProfileReader::new(input).map_err(|error| error.to_string())?;
    let (warnings, incomplete) = super::recording_warnings::recording_warnings(
        &header,
        &footer,
        maps_truncated,
        &index,
        unwinders.contains_key(&(1, header.pie_slide)),
    );
    let count = timeline.as_ref().map_or(1, Timeline::parts);
    let mut parts: Vec<Part> = (0..count)
        .map(|_| {
            let mut aggregate = Aggregate::new(Limits::default());
            aggregate.incomplete = incomplete;
            Part::new(aggregate, warnings.clone())
        })
        .collect();
    // The further events are split by the same time selection as the first; trigger windows read
    // the first event only.
    let whole = windows.is_empty();
    let extra_parts = if whole { count } else { 0 };
    let mut extra: Vec<Vec<Part>> = (0..extra_parts)
        .map(|_| {
            event_names.iter().skip(1).map(|_| Part::new(Aggregate::new(Limits::default()), BTreeSet::new())).collect()
        })
        .collect();
    let mut pt_aggregate = Aggregate::new(Limits::default());
    let mut pt_warnings = BTreeSet::new();
    let mut pt_ignored = 0_u64;
    let mut pt_unresolved = 0_u64;
    let mut pt_header = header.clone();
    "fp".clone_into(&mut pt_header.callchain);
    // Frame names (inline frames expanded) are read once for every part, when a selection needs them.
    let names = std::cell::RefCell::new(super::focus::Names::new(image, &index.modules));
    let mut batches: Vec<_> = parts
        .iter_mut()
        .map(|part| {
            super::parallel::FrameBatch::new(
                &index,
                image,
                &header,
                &unwinders,
                within,
                &mut part.aggregate,
                &mut part.warnings,
                &mut part.ignored,
                &mut part.unresolved,
                super::parallel::Select::new(options, &names, &mut part.excluded, &mut part.focus),
            )
        })
        .collect();
    let mut pt_batch = super::parallel::FrameBatch::new(
        &index,
        image,
        &pt_header,
        &unwinders,
        within,
        &mut pt_aggregate,
        &mut pt_warnings,
        &mut pt_ignored,
        &mut pt_unresolved,
        None,
    );
    let mut extra_batches: Vec<Vec<_>> = extra
        .iter_mut()
        .map(|parts| {
            parts
                .iter_mut()
                .map(|part| {
                    super::parallel::FrameBatch::new(
                        &index,
                        image,
                        &header,
                        &unwinders,
                        within,
                        &mut part.aggregate,
                        &mut part.warnings,
                        &mut part.ignored,
                        &mut part.unresolved,
                        super::parallel::Select::new(options, &names, &mut part.excluded, &mut part.focus),
                    )
                })
                .collect()
        })
        .collect();
    while let Some(record) = reader.read_record().map_err(|error| error.to_string())? {
        match record {
            Record::EventSample { event, sample } if whole => {
                let event = usize::from(event).wrapping_sub(1);
                match &timeline {
                    None => {
                        if let Some(batch) = extra_batches.first_mut().and_then(|batches| batches.get_mut(event)) {
                            batch.push(sample);
                        }
                    }
                    Some(timeline) => {
                        for &part in timeline.covering(sample.timestamp_ns) {
                            if let Some(batch) = extra_batches.get_mut(part).and_then(|batches| batches.get_mut(event))
                            {
                                batch.push(sample.clone());
                            }
                        }
                    }
                }
            }
            Record::Sample(sample) => match &mut timeline {
                None if windows.is_empty() || window_index.contains(sample.timestamp_ns) => batches[0].push(sample),
                None => {}
                Some(timeline) => {
                    if let Some((&last, others)) = timeline.sample(sample.timestamp_ns).split_last() {
                        for &part in others {
                            batches[part].push(sample.clone());
                        }
                        batches[last].push(sample);
                    }
                }
            },
            Record::PtInstruction(sample) => {
                if !windows.is_empty() {
                    return Err("untimed PT events cannot be attributed to trigger windows".into());
                }
                if timeline.is_some() {
                    return Err("untimed PT events cannot be selected by time".into());
                }
                pt_batch.push(sample);
            }
            // A loss outside a time range is not counted in it; one without a time is counted apart.
            Record::Lost { timestamp_ns, count, .. } => match &mut timeline {
                None => batches[0].lost(count),
                Some(timeline) => {
                    for &part in timeline.lost(timestamp_ns, count) {
                        batches[part].lost(count);
                    }
                }
            },
            _ => {}
        }
    }
    let sites: Vec<_> = batches.into_iter().map(super::parallel::FrameBatch::finish).collect();
    for batch in extra_batches.into_iter().flatten() {
        batch.finish();
    }
    // Each part's further events, in the order of the parts.
    let mut events: Vec<Vec<EventPart>> = extra
        .into_iter()
        .map(|parts| {
            event_names
                .iter()
                .skip(1)
                .zip(parts)
                .map(|(name, part)| EventPart {
                    name: name.clone(),
                    aggregate: part.aggregate,
                    focus: options.mode.map(|_| part.focus),
                    excluded: part.excluded,
                    ignored: part.ignored,
                    unresolved: part.unresolved,
                })
                .collect()
        })
        .collect();
    let event_times: Vec<EventTime> = times
        .iter()
        .filter_map(|&(event, enabled_ns, running_ns)| {
            Some(EventTime { event: event_names.get(usize::from(event))?.clone(), enabled_ns, running_ns })
        })
        .collect();
    pt_batch.finish();
    let pt_seen = pt_aggregate.samples > 0 || pt_ignored > 0;
    if pt_seen {
        pt_aggregate.incomplete = true;
        pt_warnings.insert("intel_pt_instruction_events_are_not_cpu_samples".to_owned());
        pt_warnings.insert("intel_pt_instruction_timing_unavailable".to_owned());
    }
    let mut pt_aggregate = pt_seen.then_some(pt_aggregate);
    let mut analyses = Vec::with_capacity(count);
    for (index_of_part, (mut part, sites)) in parts.into_iter().zip(sites).enumerate() {
        let time_window = timeline.as_ref().map(|timeline| timeline.window(index_of_part, part.aggregate.lost));
        if time_window.as_ref().is_some_and(|window| window.lost_untimed > 0) {
            part.warnings.insert("losses_without_a_time_may_fall_in_the_time_window".to_owned());
            part.aggregate.incomplete = true;
        }
        // PT events are refused by time, so they belong to the one part read without it.
        part.warnings.extend(pt_warnings.iter().cloned());
        if !within.is_empty() {
            part.warnings.insert("within_filter_can_miss_incomplete_callchains".to_owned());
        }
        if part.unresolved > 0 {
            part.warnings.insert("unresolved_frames_preserved_by_module".to_owned());
            part.aggregate.incomplete = true;
        }
        if part
            .warnings
            .iter()
            .any(|warning| warning == "target_cfi_unavailable" || warning.starts_with("cfi_unwind_stopped_"))
        {
            part.aggregate.incomplete = true;
        }
        if !whole && event_names.len() > 1 {
            part.warnings.insert("further_events_are_reported_for_the_whole_recording_only".to_owned());
        }
        let notes = super::hints::notes(&header, &mut part.aggregate, &index.modules, image, sites, &mut part.warnings);
        analyses.push(Analysis {
            header: header.clone(),
            footer: footer.clone(),
            aggregate: part.aggregate,
            pt_aggregate: pt_aggregate.take(),
            pt_ignored,
            pt_unresolved,
            modules: index.modules.clone(),
            ignored_samples: part.ignored,
            unresolved_frames: part.unresolved,
            warnings: part.warnings,
            notes,
            time_window,
            events: events.get_mut(index_of_part).map(std::mem::take).unwrap_or_default(),
            excluded_samples: part.excluded,
            focus: options.mode.map(|_| part.focus),
            share_total: false,
            event_times: event_times.clone(),
        });
    }
    Ok(analyses)
}

/// The event names of a capture that sampled several, and each event's enabled and running time.
type Events = (Vec<String>, Vec<(u8, u64, u64)>);
type Metadata = (Header, Footer, Vec<Mapping>, bool, Vec<super::windowing::Window>, Option<(u64, u64)>, Events);

fn read_metadata<R: Read>(input: &mut R) -> Result<Metadata, String> {
    let mut reader = ProfileReader::new(input).map_err(|error| error.to_string())?;
    let header = reader.header.clone();
    let mut mappings = Vec::new();
    let mut truncated = false;
    let mut footer = None;
    let mut windows = Vec::new();
    let mut events: Events = (Vec::new(), Vec::new());
    while let Some(record) = reader.read_metadata_record().map_err(|error| error.to_string())? {
        match record {
            Record::Events(names) => events.0 = names,
            Record::EventTimes { event, enabled_ns, running_ns } => events.1.push((event, enabled_ns, running_ns)),
            Record::Mapping(mapping) if mappings.len() < MAX_MAPPINGS => mappings.push(mapping),
            Record::Mapping(_) => truncated = true,
            Record::Window { trigger_ns, end_ns } => {
                if windows.len() >= 10_000
                    || windows
                        .last()
                        .is_some_and(|previous: &super::windowing::Window| previous.trigger_ns > trigger_ns)
                {
                    return Err("profile trigger windows exceed budget or are out of order".into());
                }
                windows.push(super::windowing::Window { trigger_ns, end_ns });
            }
            Record::End(value) => footer = Some(value),
            _ => {}
        }
    }
    Ok((header, footer.ok_or("profile footer missing")?, mappings, truncated, windows, reader.sample_span, events))
}

/// The first and last sample time of a recording on its clock, from one pass over its records.
pub fn sample_span<R: Read>(input: &mut R) -> Result<Option<(u64, u64)>, String> {
    read_metadata(input).map(|metadata| metadata.5)
}

pub(super) fn sample_frames(
    index: &MappingIndex,
    image: &Image,
    header: &Header,
    sample: &Sample,
    unwinders: &std::collections::BTreeMap<(u32, i64), Unwinder<'_>>,
    warnings: &mut BTreeSet<String>,
) -> Vec<Frame> {
    let kernel = matches!(sample.cpu_mode, 1 | 3 | 4);
    let mut ips = vec![(sample.ip, kernel, false)];
    match header.callchain.as_str() {
        "dwarf" if !kernel => {
            if !sample.branches.is_empty() {
                warnings.insert("recorded_branch_history_not_used_with_dwarf_callchain".to_owned());
            }
            let result = super::unwind::unwind_with(sample, 512, |ip, return_address| {
                index
                    .unwinder_key(image, header, sample.pid, sample.timestamp_ns, ip, return_address)
                    .and_then(|key| unwinders.get(&key))
            });
            if result.stop_reason != "end_of_stack" {
                warnings.insert(format!("cfi_unwind_stopped_{}", result.stop_reason));
            }
            ips.extend(result.frames.into_iter().skip(1).map(|ip| (ip, false, true)));
        }
        "dwarf" => {
            // Sampled in the kernel: its frames are the kernel part of the recorded callchain, and
            // the user stack unwinds from where the thread entered the kernel (the saved user IP).
            for &ip in &sample.callchain {
                if ip == CONTEXT_USER || ip == CONTEXT_GUEST_USER {
                    break;
                }
                if ip < CONTEXT_MAX && (ips.len() != 1 || ip != sample.ip) {
                    ips.push((ip, true, true));
                }
            }
            if let Some(user) = super::unwind::user_ip(sample) {
                let result = super::unwind::unwind_from(sample, user, 512, |ip, return_address| {
                    index
                        .unwinder_key(image, header, sample.pid, sample.timestamp_ns, ip, return_address)
                        .and_then(|key| unwinders.get(&key))
                });
                if result.stop_reason != "end_of_stack" {
                    warnings.insert(format!("cfi_unwind_stopped_{}", result.stop_reason));
                }
                // The user IP is where the syscall returns to: an instruction, not a return address.
                ips.push((user, false, false));
                ips.extend(result.frames.into_iter().skip(1).map(|ip| (ip, false, true)));
            }
        }
        "fp" | "imported_perf_script" => {
            let mut in_kernel = kernel;
            for &ip in &sample.callchain {
                if ip >= CONTEXT_MAX {
                    if ip == CONTEXT_KERNEL || ip == CONTEXT_GUEST_KERNEL {
                        in_kernel = true;
                    }
                    if ip == CONTEXT_USER || ip == CONTEXT_GUEST_USER {
                        in_kernel = false;
                    }
                } else if ips.len() != 1 || ip != sample.ip {
                    ips.push((ip, in_kernel, true));
                }
            }
        }
        "lbr" => ips.extend(sample.branches.iter().map(|branch| (branch.from, false, false))),
        "none" => {}
        _ => {
            warnings.insert("unknown_or_unavailable_callchain_mode".to_owned());
        }
    }
    let mut frames: Vec<Frame> = ips
        .into_iter()
        .map(|(ip, kernel, return_address)| {
            index.frame(image, header, sample.pid, sample.timestamp_ns, ip, kernel, return_address)
        })
        .collect();
    // Kernel frames without names (no readable kallsyms) are all `[kernel]:unknown`: a run of
    // them is one frame of the path, not a recursion of one function.
    frames.dedup_by(|frame, previous| {
        frame.function == previous.function && frame.function.start.is_none() && frame.function.module == 2
    });
    frames
}
