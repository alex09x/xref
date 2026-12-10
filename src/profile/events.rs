/*
 * XRef — the columns of a capture that sampled several events: shares per event and ratios
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! `live profile --event cycles --event cache-misses` samples each event with its own sampler per
//! thread. The reports then give one column per event, the share of that event's samples, and the
//! ratios two events make: cache and branch misses per thousand cycles, instructions per cycle.
//! The sums of the periods estimate each event's count, so the ratios read counts, not samples.
#![allow(clippy::cast_precision_loss)] // Shares and ratios are for reading.

use serde::Serialize;
use std::collections::BTreeMap;
use std::io::Write;

use super::aggregate::{Aggregate, FunctionKey};
use super::analyze::{Analysis, EventTime};
use super::report::{label, percent};
use crate::image::Image;

/// One event's samples in a row.
#[derive(Clone, Debug, Serialize)]
pub struct Cell {
    pub event: String,
    pub samples: u64,
    /// Of the event's samples.
    pub percent: f64,
    /// Summed sample periods: the event's count, estimated.
    pub period: u64,
}

/// Ratios of two events' counts in a row, when both were sampled.
#[derive(Clone, Debug, Default, Serialize)]
#[allow(clippy::struct_field_names)] // Each ratio is named by the count it divides by.
pub struct Ratios {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cache_misses_per_kilo_cycle: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub branch_misses_per_kilo_cycle: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub instructions_per_cycle: Option<f64>,
}

impl Ratios {
    fn of(cells: &[Cell]) -> Self {
        let count = |name: &str| cells.iter().find(|cell| cell.event == name).map(|cell| cell.period as f64);
        let per = |numerator: Option<f64>, scale: f64| match (numerator, count("cycles")) {
            (Some(numerator), Some(cycles)) if cycles > 0.0 => Some(numerator * scale / cycles),
            _ => None,
        };
        Self {
            cache_misses_per_kilo_cycle: per(count("cache-misses"), 1000.0),
            branch_misses_per_kilo_cycle: per(count("branch-misses"), 1000.0),
            instructions_per_cycle: per(count("instructions"), 1.0),
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Row {
    pub label: String,
    pub cells: Vec<Cell>,
    #[serde(flatten)]
    pub ratios: Ratios,
}

#[derive(Clone, Debug, Serialize)]
pub struct EventsReport {
    /// The events, the first leading (the other reports read it).
    pub events: Vec<String>,
    pub samples: Vec<u64>,
    pub periods: Vec<u64>,
    pub times: Vec<EventTime>,
    pub functions: Vec<Row>,
    pub paths: Vec<Row>,
}

/// Every event with its counts, the leading one first.
pub fn aggregates(analysis: &Analysis) -> Vec<(&str, &Aggregate)> {
    std::iter::once((analysis.header.event.as_str(), &analysis.aggregate))
        .chain(analysis.events.iter().map(|event| (event.name.as_str(), &event.aggregate)))
        .collect()
}

fn cells(events: &[(&str, &Aggregate)], value: impl Fn(&Aggregate) -> (u64, u64)) -> Vec<Cell> {
    events
        .iter()
        .map(|(name, aggregate)| {
            let (samples, period) = value(aggregate);
            Cell { event: (*name).to_owned(), samples, percent: percent(samples, aggregate.samples), period }
        })
        .collect()
}

/// Makes `event` lead `analysis` (`profile report --sort`, #390): its counts take the place of the
/// leading event's, which becomes the first further event, so the rows rank by it, its column comes
/// first and the views of one event read it.
pub fn lead(analysis: &mut Analysis, event: &str) -> Result<(), String> {
    if analysis.header.event == event {
        return Ok(());
    }
    let Some(index) = analysis.events.iter().position(|part| part.name == event) else {
        let names: Vec<&str> = aggregates(analysis).iter().map(|(name, _)| *name).collect();
        return Err(format!("--sort {event}: the report has the events {}", names.join(", ")));
    };
    let mut part = analysis.events.remove(index);
    std::mem::swap(&mut analysis.header.event, &mut part.name);
    std::mem::swap(&mut analysis.aggregate, &mut part.aggregate);
    // Losses and an incomplete recording are of the whole recording: they stay with the lead.
    std::mem::swap(&mut analysis.aggregate.lost, &mut part.aggregate.lost);
    std::mem::swap(&mut analysis.aggregate.incomplete, &mut part.aggregate.incomplete);
    std::mem::swap(&mut analysis.focus, &mut part.focus);
    std::mem::swap(&mut analysis.excluded_samples, &mut part.excluded);
    std::mem::swap(&mut analysis.ignored_samples, &mut part.ignored);
    std::mem::swap(&mut analysis.unresolved_frames, &mut part.unresolved);
    analysis.events.insert(0, part);
    Ok(())
}

/// Rows by the leading event's share, then by each further event's in column order, then by name.
fn by_rank(a: &Row, b: &Row) -> std::cmp::Ordering {
    let shares = a.cells.iter().zip(&b.cells).map(|(a, b)| b.percent.total_cmp(&a.percent));
    shares.fold(std::cmp::Ordering::Equal, std::cmp::Ordering::then).then_with(|| a.label.cmp(&b.label))
}

/// The `top` rows of `keys`, ranked by the leading event.
fn ranked<K: Ord + Clone>(
    events: &[(&str, &Aggregate)],
    keys: impl Iterator<Item = K>,
    value: impl Fn(&Aggregate, &K) -> (u64, u64),
    name: impl Fn(&K) -> String,
    top: usize,
) -> Vec<Row> {
    let keys: std::collections::BTreeSet<K> = keys.collect();
    let mut rows: Vec<Row> = keys
        .into_iter()
        .map(|key| {
            let cells = cells(events, |aggregate| value(aggregate, &key));
            Row { label: name(&key), ratios: Ratios::of(&cells), cells }
        })
        .collect();
    rows.sort_by(by_rank);
    rows.truncate(top);
    rows
}

/// The event columns of a capture that sampled several events; `None` for one event.
pub fn report(analysis: &Analysis, image: &Image, top: usize) -> Option<EventsReport> {
    if analysis.events.is_empty() {
        return None;
    }
    let events = aggregates(analysis);
    let functions = ranked(
        &events,
        events.iter().flat_map(|(_, aggregate)| aggregate.functions.keys().copied()),
        |aggregate, key| {
            aggregate.functions.get(key).map_or((0, 0), |counts| (counts.self_samples, counts.self_period))
        },
        |key| label(image, &analysis.modules, *key),
        top,
    );
    let paths = ranked(
        &events,
        events.iter().flat_map(|(_, aggregate)| aggregate.paths.keys().cloned()),
        |aggregate, key: &Vec<FunctionKey>| {
            (aggregate.paths.get(key).copied().unwrap_or(0), aggregate.path_periods.get(key).copied().unwrap_or(0))
        },
        |key| key.iter().map(|frame| label(image, &analysis.modules, *frame)).collect::<Vec<_>>().join(" -> "),
        top,
    );
    Some(EventsReport {
        events: events.iter().map(|(name, _)| (*name).to_owned()).collect(),
        samples: events.iter().map(|(_, aggregate)| aggregate.samples).collect(),
        periods: events.iter().map(|(_, aggregate)| aggregate.total_period).collect(),
        times: analysis.event_times.clone(),
        functions,
        paths,
    })
}

/// The line rows of every event, joined by file and line; a line keeps no periods, so its row has
/// shares and no ratios.
pub fn lines(analysis: &Analysis, image: &Image, top: usize) -> Result<Vec<Row>, String> {
    let events = aggregates(analysis);
    let mut by_line: BTreeMap<(String, u64), Vec<u64>> = BTreeMap::new();
    for (index, (_, aggregate)) in events.iter().enumerate() {
        let (rows, _, _) = super::lines::collect(image, aggregate)?;
        for row in rows {
            by_line.entry((row.file, row.line)).or_insert_with(|| vec![0; events.len()])[index] = row.samples;
        }
    }
    let mut rows: Vec<Row> = by_line
        .into_iter()
        .map(|((file, line), samples)| {
            let cells: Vec<Cell> = events
                .iter()
                .zip(samples)
                .map(|((name, aggregate), samples)| Cell {
                    event: (*name).to_owned(),
                    samples,
                    percent: percent(samples, aggregate.samples),
                    period: 0,
                })
                .collect();
            Row { label: format!("{file}:{line}"), cells, ratios: Ratios::default() }
        })
        .collect();
    rows.sort_by(by_rank);
    rows.truncate(top);
    Ok(rows)
}

fn ratio_text(ratios: &Ratios) -> String {
    let mut parts = Vec::new();
    if let Some(value) = ratios.cache_misses_per_kilo_cycle {
        parts.push(format!("{value:>8.2} cache-miss/kcyc"));
    }
    if let Some(value) = ratios.branch_misses_per_kilo_cycle {
        parts.push(format!("{value:>8.2} branch-miss/kcyc"));
    }
    if let Some(value) = ratios.instructions_per_cycle {
        parts.push(format!("{value:>6.2} IPC"));
    }
    parts.join("  ")
}

/// Rows with one share per event, then the ratios, then the name.
pub fn write_rows(rows: &[Row], out: &mut dyn Write) -> std::io::Result<()> {
    for row in rows {
        let shares: Vec<String> = row.cells.iter().map(|cell| format!("{:>7.2}%", cell.percent)).collect();
        let ratios = ratio_text(&row.ratios);
        let ratios = if ratios.is_empty() { String::new() } else { format!("  {ratios}") };
        writeln!(out, "{}{ratios}  {}", shares.join(" "), row.label)?;
    }
    Ok(())
}

/// The events, their samples and counts, how long each was counted, and the column order; a view
/// of the leading event only (`columns` false) says its rows are of that event.
pub fn write_summary(report: &EventsReport, columns: bool, out: &mut dyn Write) -> std::io::Result<()> {
    for (index, event) in report.events.iter().enumerate() {
        let time = report.times.iter().find(|time| &time.event == event).map_or_else(String::new, |time| {
            let share = percent(time.running_ns, time.enabled_ns);
            let multiplexed =
                if time.multiplexed() { format!(", multiplexed: counted {share:.1}% of it") } else { String::new() };
            format!(", enabled {:.3} s{multiplexed}", time.enabled_ns as f64 / 1e9)
        });
        writeln!(
            out,
            "event {}: {} samples, {} counted{time}{}",
            event,
            report.samples[index],
            report.periods[index],
            if index == 0 { " (leads)" } else { "" }
        )?;
    }
    let lead = report.events.first().map_or("", String::as_str);
    if !columns {
        return writeln!(out, "rows: samples of {lead}, the leading event (--sort picks another)");
    }
    writeln!(
        out,
        "columns: self share of {}, then ratios of the counted events; rows ranked by {lead}",
        report.events.join(", ")
    )
}

/// `profile diff` of two captures: the leading events as before, then each further event both
/// sampled, compared the same way (its counts take the place of the leading event's).
#[allow(clippy::too_many_arguments)] // The arguments of `diff::write`, with the analyses it swaps.
pub fn diff(
    image: &Image,
    other: &Image,
    old: &mut Analysis,
    new: &mut Analysis,
    cross_build: bool,
    top: usize,
    json: bool,
    min_delta: f64,
    out: &mut dyn Write,
) -> Result<(), Box<dyn std::error::Error>> {
    let shared: Vec<String> = old
        .events
        .iter()
        .map(|event| event.name.clone())
        .filter(|name| new.events.iter().any(|event| &event.name == name))
        .collect();
    if shared.is_empty() {
        return super::diff::write(image, other, old, new, cross_build, top, json, min_delta, out);
    }
    let mut sections = Vec::with_capacity(shared.len() + 1);
    let mut lead = Vec::new();
    super::diff::write(image, other, old, new, cross_build, top, json, min_delta, &mut lead)?;
    sections.push((old.header.event.clone(), lead));
    for name in shared {
        let position = |analysis: &Analysis| analysis.events.iter().position(|event| event.name == name);
        let (Some(before), Some(after)) = (position(old), position(new)) else { continue };
        std::mem::swap(&mut old.aggregate, &mut old.events[before].aggregate);
        std::mem::swap(&mut new.aggregate, &mut new.events[after].aggregate);
        let mut section = Vec::new();
        let result = super::diff::write(image, other, old, new, cross_build, top, json, min_delta, &mut section);
        std::mem::swap(&mut old.aggregate, &mut old.events[before].aggregate);
        std::mem::swap(&mut new.aggregate, &mut new.events[after].aggregate);
        result?;
        sections.push((name, section));
    }
    if json {
        let mut events = serde_json::Map::new();
        for (name, bytes) in sections {
            events.insert(name, serde_json::from_slice(&bytes)?);
        }
        serde_json::to_writer_pretty(&mut *out, &serde_json::json!({ "events": events }))?;
        writeln!(out)?;
    } else {
        for (name, bytes) in sections {
            writeln!(out, "event {name}:")?;
            out.write_all(&bytes)?;
        }
    }
    Ok(())
}

/// One event's counts of a function in a report row: self and total, samples and counted periods.
#[derive(Clone, Debug, Serialize)]
pub struct EventCounts {
    pub event: String,
    #[serde(flatten)]
    pub counts: super::aggregate::Counts,
    /// Of the event's samples.
    pub self_percent: f64,
    pub total_percent: f64,
}

/// The ratios of a function's counts: of its own code (self) and with its callees (total).
#[derive(Clone, Debug, Serialize)]
pub struct RowRatios {
    #[serde(rename = "self")]
    pub own: Ratios,
    pub total: Ratios,
}

/// Each event's counts of `key` and their ratios, the leading event first; none for one event.
pub fn function_counts(analysis: &Analysis, key: &FunctionKey) -> (Vec<EventCounts>, Option<RowRatios>) {
    if analysis.events.is_empty() {
        return (Vec::new(), None);
    }
    let events = aggregates(analysis);
    let (counts, ratios) = row_counts(events.iter().map(|(name, aggregate)| {
        (*name, aggregate.functions.get(key).copied().unwrap_or_default(), aggregate.samples)
    }));
    (counts, Some(ratios))
}

/// The per-event block of any report row from each event's name, the row's counts and the
/// event's samples (the base of its shares): the counts with their shares, and their ratios.
pub fn row_counts<'a>(
    events: impl Iterator<Item = (&'a str, super::aggregate::Counts, u64)>,
) -> (Vec<EventCounts>, RowRatios) {
    let counts: Vec<EventCounts> = events
        .map(|(name, counts, samples)| EventCounts {
            event: name.to_owned(),
            counts,
            self_percent: percent(counts.self_samples, samples),
            total_percent: percent(counts.total_samples, samples),
        })
        .collect();
    let of = |value: fn(&super::aggregate::Counts) -> (u64, u64)| {
        let cells: Vec<Cell> = counts
            .iter()
            .map(|event| {
                let (samples, period) = value(&event.counts);
                Cell { event: event.event.clone(), samples, percent: 0.0, period }
            })
            .collect();
        Ratios::of(&cells)
    };
    let ratios = RowRatios {
        own: of(|counts| (counts.self_samples, counts.self_period)),
        total: of(|counts| (counts.total_samples, counts.total_period)),
    };
    (counts, ratios)
}

/// Each event's samples and counted periods of the call chain `frames`, and their ratios, the
/// leading event first; none for one event.
pub fn path_counts(analysis: &Analysis, frames: &Vec<FunctionKey>) -> (Vec<Cell>, Option<Ratios>) {
    if analysis.events.is_empty() {
        return (Vec::new(), None);
    }
    let events = aggregates(analysis);
    let cells = cells(&events, |aggregate| {
        (aggregate.paths.get(frames).copied().unwrap_or(0), aggregate.path_periods.get(frames).copied().unwrap_or(0))
    });
    let ratios = Ratios::of(&cells);
    (cells, Some(ratios))
}
