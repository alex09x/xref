/*
 * XRef — selecting samples by the frames they pass through: --exclude, --within by name, --of
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Each sample's call chain is read with its inline frames expanded (from the target's DWARF):
//! innermost first, every frame with its name and the source line it was at. `--exclude` drops
//! the samples a frame of which matches, `--within` by name keeps those passing through a match
//! (a library function too), and `--of FN` with `--by line`, `--by caller` or `--by caller-path`
//! counts, for each sample through FN, FN's own line, the frame that called FN, or the chain of
//! callers above it.

use serde::Serialize;
use std::collections::HashMap;

use super::aggregate::{Frame, FunctionKey};
use super::report::label;
use crate::image::Image;
use crate::simple_regex::SimpleRegex;

/// A function pattern: a name or glob (`verify*`, `*memcmp*`), or a regex between slashes.
#[derive(Clone, Debug)]
pub enum Pattern {
    Glob(String),
    Regex(SimpleRegex),
}

impl Pattern {
    pub fn parse(text: &str) -> Result<Self, String> {
        match text.strip_prefix('/').and_then(|rest| rest.strip_suffix('/')) {
            Some(regex) if !regex.is_empty() => SimpleRegex::compile(regex).map(Self::Regex),
            _ => Ok(Self::Glob(text.to_owned())),
        }
    }

    /// Whether the frame named `name` (`module:function`, or a function) matches: the whole
    /// name, the function without its module, or with only the module's file name
    /// (`libc.so.6:memcpy`). A plain name also matches the variant glibc's ifunc resolved it to
    /// (`memcpy` the leaf `__memcpy_avx512_unaligned_erms`).
    pub fn matches(&self, name: &str) -> bool {
        let (module, bare) = name.split_once(':').filter(|(module, _)| !module.contains("::")).unwrap_or(("", name));
        let short = (!module.is_empty()).then(|| format!("{}:{bare}", module.rsplit('/').next().unwrap_or(module)));
        let texts = [Some(name), Some(bare), short.as_deref()];
        match self {
            Self::Glob(glob) => {
                texts.iter().flatten().any(|text| super::callsite::glob(glob, text)) || ifunc_variant(glob, bare)
            }
            Self::Regex(regex) => texts.iter().flatten().any(|text| regex.is_match(text)),
        }
    }
}

/// Whether `bare` is a variant glibc names after the plain function `name`: `__memcpy_avx2_movbe`.
fn ifunc_variant(name: &str, bare: &str) -> bool {
    !name.is_empty()
        && !name.contains(['*', '?', '[', ':'])
        && bare.strip_prefix("__").and_then(|rest| rest.strip_prefix(name)).is_some_and(|rest| rest.starts_with('_'))
}

/// One frame of a sample, inline frames counted: its name and the source line it was at.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Expanded {
    pub name: String,
    pub place: Option<String>,
}

/// Names a sample's frames, with the inline frames of the target expanded; caches both.
pub struct Names<'a> {
    image: &'a Image,
    modules: &'a [super::resolve::Module],
    labels: HashMap<FunctionKey, String>,
    inline: Option<crate::inline_frames::Index>,
    /// Whether a physical frame (its function, and in the target the instruction its inline frames
    /// hang on) matches `--exclude`, `--within` and `--of`: named and matched once, not per sample.
    verdicts: HashMap<(FunctionKey, Option<u64>), Verdict>,
}

/// What the patterns say of one physical frame and its inline frames.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Verdict {
    /// A frame matches `--exclude`: the sample is left out.
    pub excluded: bool,
    /// A frame matches `--within`.
    pub within: bool,
    /// A frame matches `--of`: the sample goes through the function.
    pub of: bool,
}

impl<'a> Names<'a> {
    pub fn new(image: &'a Image, modules: &'a [super::resolve::Module]) -> Self {
        Self { image, modules, labels: HashMap::new(), inline: None, verdicts: HashMap::new() }
    }

    /// Whether `options` leaves out a sample with these frames (`--exclude`), whether a frame of it
    /// matches a `--within` pattern, and whether one matches an `--of` pattern (a sample through
    /// no `--of` function counts for nothing there). Each physical frame is expanded and matched
    /// once, and the answer kept: the names of a frame and its inline frames depend on nothing else.
    pub fn select(&mut self, frames: &[Frame], options: &SampleOptions) -> Verdict {
        let mut sample = Verdict::default();
        for frame in frames {
            // Inline frames exist in the target only: elsewhere the function names the frame.
            let key = (frame.function, frame.instruction.filter(|_| frame.function.module == 1));
            let verdict = if let Some(&verdict) = self.verdicts.get(&key) {
                verdict
            } else {
                let named = self.expand(std::slice::from_ref(frame));
                let of = named.iter().any(|frame| options.of.iter().any(|pattern| pattern.matches(&frame.name)));
                let verdict = Verdict { excluded: options.excluded(&named), within: options.within(&named), of };
                self.verdicts.insert(key, verdict);
                verdict
            };
            sample.excluded |= verdict.excluded;
            sample.within |= verdict.within;
            sample.of |= verdict.of;
            if sample.excluded {
                break;
            }
        }
        sample
    }

    /// The frames of `frames` (leaf first), each physical frame followed by none or more inline
    /// frames inside it, innermost first.
    pub fn expand(&mut self, frames: &[Frame]) -> Vec<Expanded> {
        let mut out = Vec::with_capacity(frames.len());
        for frame in frames {
            let label = self
                .labels
                .entry(frame.function)
                .or_insert_with(|| label(self.image, self.modules, frame.function))
                .clone();
            let chain = match (frame.function.module, frame.instruction) {
                (1, Some(address)) => {
                    let image = self.image;
                    self.inline.get_or_insert_with(|| crate::inline_frames::Index::new(image)).at(address)
                }
                _ => std::sync::Arc::default(),
            };
            if chain.is_empty() {
                out.push(Expanded { name: label, place: None });
                continue;
            }
            for (index, inline) in chain.iter().enumerate() {
                // The outermost frame is the function itself: its symbol names it as reports do.
                let name = match (&inline.function, index + 1 == chain.len()) {
                    (_, true) => label.clone(),
                    (Some(function), false) => format!("target:{function}"),
                    (None, false) => "target:??".to_owned(),
                };
                let place = inline
                    .file
                    .as_ref()
                    .map(|file| inline.line.map_or_else(|| file.clone(), |line| format!("{file}:{line}")));
                out.push(Expanded { name, place });
            }
        }
        out
    }
}

/// What `--of FN` counts for each sample through FN.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// FN's own source line, with the frame FN called there.
    Line,
    /// The frame that called FN.
    Caller,
    /// FN and up to this many frames above it.
    CallerPath(usize),
}

/// How the samples are selected and what is counted per sample through FN.
#[derive(Clone, Debug, Default)]
pub struct SampleOptions {
    pub exclude: Vec<Pattern>,
    pub within: Vec<Pattern>,
    pub of: Vec<Pattern>,
    pub mode: Option<Mode>,
}

impl SampleOptions {
    pub const fn reads_names(&self) -> bool {
        !self.exclude.is_empty() || !self.within.is_empty() || self.mode.is_some()
    }

    pub fn excluded(&self, frames: &[Expanded]) -> bool {
        frames.iter().any(|frame| self.exclude.iter().any(|pattern| pattern.matches(&frame.name)))
    }

    pub fn within(&self, frames: &[Expanded]) -> bool {
        frames.iter().any(|frame| self.within.iter().any(|pattern| pattern.matches(&frame.name)))
    }
}

/// The counts of `--of FN` over one event's samples.
#[derive(Clone, Debug, Default)]
pub struct Focus {
    /// Samples through FN.
    pub samples: u64,
    pub period: u64,
    /// Per row (its parts as `Mode` lays them out): samples and period.
    pub rows: HashMap<Vec<String>, (u64, u64)>,
    /// Per row: samples and period with FN the innermost frame (in its own code).
    pub own: HashMap<Vec<String>, (u64, u64)>,
}

impl Focus {
    /// Counts one sample: at FN's innermost frame in `frames` (inline frames counted).
    pub fn add(&mut self, of: &[Pattern], mode: Mode, frames: &[Expanded], period: u64) {
        let Some(at) = frames.iter().position(|frame| of.iter().any(|pattern| pattern.matches(&frame.name))) else {
            return;
        };
        self.samples += 1;
        self.period = self.period.saturating_add(period);
        let function = frames[at].name.clone();
        let key = match mode {
            Mode::Line => {
                let place = frames[at].place.clone().unwrap_or_else(|| "(no line)".to_owned());
                let callee =
                    at.checked_sub(1).map_or_else(|| "(its own code)".to_owned(), |inner| frames[inner].name.clone());
                vec![function, place, callee]
            }
            Mode::Caller => {
                vec![function, frames.get(at + 1).map_or_else(|| "(no caller)".to_owned(), |f| f.name.clone())]
            }
            Mode::CallerPath(depth) => std::iter::once(function)
                .chain(frames.iter().skip(at + 1).take(depth).map(|f| f.name.clone()))
                .collect(),
        };
        if at == 0 {
            let own = self.own.entry(key.clone()).or_insert((0, 0));
            own.0 += 1;
            own.1 = own.1.saturating_add(period);
        }
        let row = self.rows.entry(key).or_insert((0, 0));
        row.0 += 1;
        row.1 = row.1.saturating_add(period);
    }

    /// The counts of the row `parts`: self in FN's own code, total through it.
    pub fn counts(&self, parts: &[String]) -> super::aggregate::Counts {
        let (total_samples, total_period) = self.rows.get(parts).copied().unwrap_or_default();
        let (self_samples, self_period) = self.own.get(parts).copied().unwrap_or_default();
        super::aggregate::Counts { self_samples, total_samples, self_period, total_period }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Row {
    pub parts: Vec<String>,
    pub samples: u64,
    /// Of the samples through FN.
    pub percent_of_function: f64,
    /// Of the samples the report counts (`--share`).
    pub percent: f64,
}

/// The rows of `focus`, most samples first.
pub fn rows(focus: &Focus, base: u64, top: usize) -> Vec<Row> {
    let mut rows: Vec<Row> = focus
        .rows
        .iter()
        .map(|(parts, (samples, _))| Row {
            parts: parts.clone(),
            samples: *samples,
            percent_of_function: super::report::percent(*samples, focus.samples),
            percent: super::report::percent(*samples, base),
        })
        .collect();
    rows.sort_by(|a, b| b.samples.cmp(&a.samples).then_with(|| a.parts.cmp(&b.parts)));
    rows.truncate(top);
    rows
}

/// `profile report --of FN` with `--by line`, `--by caller` or `--by caller-path`.
pub fn write(
    analysis: &super::analyze::Analysis,
    mode: Mode,
    top: usize,
    json: bool,
    out: &mut dyn std::io::Write,
) -> Result<(), Box<dyn std::error::Error>> {
    let Some(focus) = &analysis.focus else { return Err("the analysis counted no --of function".into()) };
    if focus.samples == 0 {
        return Err("no sample passes through the --of function".into());
    }
    let base = analysis.share_base();
    let rows = rows(focus, base, top);
    // A further event's share of the same rows, when several events were sampled.
    let events: Vec<(&str, &Focus)> =
        analysis.events.iter().filter_map(|event| Some((event.name.as_str(), event.focus.as_ref()?))).collect();
    let share = |focus: &Focus, parts: &[String]| {
        super::report::percent(focus.rows.get(parts).map_or(0, |row| row.0), focus.samples)
    };
    if json {
        let rows: Vec<serde_json::Value> = rows
            .iter()
            .map(|row| {
                let others: serde_json::Map<String, serde_json::Value> =
                    events.iter().map(|(name, focus)| ((*name).to_owned(), share(focus, &row.parts).into())).collect();
                let mut value = serde_json::json!({ "row": row, "events": others });
                // Every event's self and total samples, periods and shares, and their ratios.
                if !events.is_empty() {
                    let lead = (analysis.header.event.as_str(), focus.counts(&row.parts), analysis.aggregate.samples);
                    let further = analysis.events.iter().filter_map(|event| {
                        Some((event.name.as_str(), event.focus.as_ref()?.counts(&row.parts), event.aggregate.samples))
                    });
                    let (counts, ratios) = super::events::row_counts(std::iter::once(lead).chain(further));
                    value["event_counts"] = serde_json::json!(counts);
                    value["ratios"] = serde_json::json!(ratios);
                }
                value
            })
            .collect();
        let summary = serde_json::json!({
            "samples": focus.samples, "percent": super::report::percent(focus.samples, base),
            "profile_samples": analysis.aggregate.samples, "excluded_samples": analysis.excluded_samples,
            "rows": rows,
        });
        serde_json::to_writer_pretty(&mut *out, &summary)?;
        writeln!(out)?;
        return Ok(());
    }
    let what = match mode {
        Mode::Line => "its lines (with the frame each called)",
        Mode::Caller => "the frame that called it",
        Mode::CallerPath(_) => "the frames above it",
    };
    writeln!(
        out,
        "{} samples through the --of function ({:.2}% of {}), by {what}",
        focus.samples,
        super::report::percent(focus.samples, base),
        base
    )?;
    if !events.is_empty() {
        let names: Vec<&str> = events.iter().map(|(name, _)| *name).collect();
        writeln!(out, "columns: share of the function's samples, then of {}", names.join(", "))?;
    }
    for row in &rows {
        let others: String = events.iter().fold(String::new(), |mut text, (_, focus)| {
            let _ = std::fmt::Write::write_fmt(&mut text, format_args!(" {:>7.2}%", share(focus, &row.parts)));
            text
        });
        let text = match mode {
            Mode::Line => format!("{}  {}  -> {}", row.parts[1], row.parts[0], row.parts[2]),
            Mode::Caller | Mode::CallerPath(_) => row.parts.join(" <- "),
        };
        writeln!(out, "{:>7.2}%{others} {:>10}  {text}", row.percent_of_function, row.samples)?;
    }
    if focus.rows.len() > rows.len() {
        writeln!(out, "{} more rows", focus.rows.len() - rows.len())?;
    }
    Ok(())
}

/// The `--within` addresses and the sample options of `profile report`: a `--within` that names no
/// function of the binary is a pattern over every frame (a library function, a glob).
pub fn options(
    image: &Image,
    by: super::cli::GroupBy,
    of: &[String],
    within: &[String],
    exclude: &[String],
    depth: usize,
) -> Result<(std::collections::BTreeSet<u64>, SampleOptions), String> {
    use super::cli::GroupBy;
    if !(1..=64).contains(&depth) {
        return Err("--depth must be in 1..=64".to_owned());
    }
    let mode = match (by, of.is_empty()) {
        (GroupBy::Callsite | GroupBy::Caller, true) => {
            return Err("--by callsite and --by caller need --of FUNCTION".to_owned());
        }
        (GroupBy::Callsite, false) | (_, true) => None,
        (GroupBy::Line, false) => Some(Mode::Line),
        (GroupBy::Caller, false) => Some(Mode::Caller),
        (GroupBy::CallerPath, false) => Some(Mode::CallerPath(depth)),
        _ => return Err("--of goes with --by callsite, line, caller or caller-path".to_owned()),
    };
    let mut addresses = std::collections::BTreeSet::new();
    let mut patterns = Vec::new();
    for spec in within {
        match crate::graph::resolve(image, spec) {
            Ok(range) => {
                addresses.insert(range.start);
            }
            Err(_) => patterns.push(Pattern::parse(spec)?),
        }
    }
    let parse = |specs: &[String]| specs.iter().map(|spec| Pattern::parse(spec)).collect::<Result<Vec<_>, _>>();
    let options = SampleOptions { exclude: parse(exclude)?, within: patterns, of: parse(of)?, mode };
    Ok((addresses, options))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::{Expanded, Focus, Mode, Pattern};

    fn frames(names: &[(&str, Option<&str>)]) -> Vec<Expanded> {
        names
            .iter()
            .map(|(name, place)| Expanded { name: (*name).to_owned(), place: place.map(str::to_owned) })
            .collect()
    }

    #[test]
    fn a_pattern_is_a_name_a_glob_or_a_regex() {
        assert!(Pattern::parse("verify*").unwrap().matches("target:verify_block"));
        assert!(Pattern::parse("*memcmp*").unwrap().matches("/usr/lib/libc.so.6:__memcmp_avx2_movbe"));
        assert!(!Pattern::parse("memcmp").unwrap().matches("target:memcmp_wrapper"));
        assert!(
            Pattern::parse("/^verify_(a|b)/").is_err()
                || Pattern::parse("/^verify_/").unwrap().matches("target:verify_x")
        );
        assert!(Pattern::parse("app::State::load").unwrap().matches("target:app::State::load"));
        // A library leaf by every name the report gives it, its library's file name, or the plain
        // function its ifunc variant implements.
        let leaf = "/usr/lib/x86_64-linux-gnu/libc.so.6:__memcpy_avx512_unaligned_erms";
        for spec in [
            "__memcpy_avx512_unaligned_erms",
            "libc.so.6:__memcpy_avx512_unaligned_erms",
            leaf,
            "memcpy",
            "libc.so.6:*memcpy*",
        ] {
            assert!(Pattern::parse(spec).unwrap().matches(leaf), "{spec}");
        }
        assert!(!Pattern::parse("memcpy").unwrap().matches("/usr/lib/libc.so.6:__memcpyx"));
        assert!(!Pattern::parse("mem").unwrap().matches(leaf));
        assert!(!Pattern::parse("ld.so:memcpy").unwrap().matches(leaf));
    }

    #[test]
    fn line_caller_and_path_rows_start_at_the_innermost_frame_of_fn() {
        // leaf memcmp (library) <- lookup_small (inlined into scan at scan.c:12) <- scan <- main
        let sample = frames(&[
            ("libc.so.6:memcmp", None),
            ("target:lookup_small", Some("scan.c:4")),
            ("target:scan", Some("scan.c:12")),
            ("target:main", Some("scan.c:30")),
        ]);
        let of = [Pattern::parse("scan").unwrap()];
        let mut line = Focus::default();
        line.add(&of, Mode::Line, &sample, 1);
        assert_eq!(line.rows.keys().next().unwrap(), &["target:scan", "scan.c:12", "target:lookup_small"]);
        let mut caller = Focus::default();
        caller.add(&of, Mode::Caller, &sample, 1);
        assert_eq!(caller.rows.keys().next().unwrap(), &["target:scan", "target:main"]);
        let mut path = Focus::default();
        path.add(&of, Mode::CallerPath(2), &sample, 1);
        assert_eq!(path.rows.keys().next().unwrap(), &["target:scan", "target:main"]);
        let mut none = Focus::default();
        none.add(&[Pattern::parse("absent").unwrap()], Mode::Caller, &sample, 1);
        assert_eq!(none.samples, 0);
    }
}
