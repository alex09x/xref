/*
 * XRef — Binary analysis
 * Copyright (c) 2026 Alexander Panasenko
 *
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */
use super::aggregate::FunctionKey;
use super::analyze::Analysis;
use crate::image::Image;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;

#[derive(Serialize)]
struct Row {
    /// Function start in the before profile's module (the target image for target rows).
    before: Option<u64>,
    after: Option<u64>,
    before_label: Option<String>,
    after_label: Option<String>,
    /// `target`, or the shared module, kernel or vdso path.
    module: String,
    before_percent: f64,
    after_percent: f64,
    delta_percent: Option<f64>,
    /// `same_image`, `heuristic` (cross-build target match), `same_module` (one library build),
    /// `by_name` (a library or kernel function of the same name in both), `only_before` /
    /// `only_after` (no counterpart on the other side), or `unmatched` (not tried).
    pairing: &'static str,
    /// The code-match score of a `heuristic` pair.
    #[serde(skip_serializing_if = "Option::is_none")]
    score: Option<u64>,
}

use super::report::{label, percent};

mod sides;
pub use sides::{check_sides, recorded_image};

/// A function outside the target, keyed by its printed label (`/usr/lib/…/libc.so.6:memset`).
struct Shared {
    label: String,
    count: u64,
    start: Option<u64>,
    module: String,
    sha256: Option<String>,
}

/// The pairing key of a function outside the target.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Key {
    /// A named function (`…/libc.so.6:memset`, `[kernel]:do_syscall_64`): paired by its label.
    Named(String),
    /// An unnamed function of a verified library build (`fn_ADDR`, `unknown`): an offset means
    /// something only within that build.
    Unnamed { label: String, build: String },
    /// An unnamed function of the kernel or vdso, paired by label (`[kernel]:unknown`).
    System(String),
    /// Unnamed and of an unverified library: never paired (the file may have been replaced).
    Unpaired { side: u8, label: String },
}

fn shared_key(label: String, named: bool, kind: &str, sha256: Option<&str>, side: u8) -> Key {
    if named {
        Key::Named(label)
    } else if matches!(kind, "kernel" | "vdso") {
        Key::System(label)
    } else if let Some(build) = sha256 {
        Key::Unnamed { label, build: build.to_owned() }
    } else {
        Key::Unpaired { side, label }
    }
}

fn shared_counts(analysis: &Analysis, image: &Image, side: u8) -> BTreeMap<Key, Shared> {
    let mut out: BTreeMap<Key, Shared> = BTreeMap::new();
    for (key, counts) in &analysis.aggregate.functions {
        if key.module == 1 || counts.self_samples == 0 {
            continue;
        }
        let module =
            analysis.modules.get(usize::try_from(key.module).unwrap_or(usize::MAX)).filter(|m| m.id == key.module);
        let named = key.start.is_some_and(|start| {
            module.and_then(|m| m.names.as_deref()).is_some_and(|names| names.name_at(start).is_some())
        });
        let text = label(image, &analysis.modules, *key);
        let sha = module.and_then(|m| m.sha256.as_deref());
        let kind = module.map_or("unknown", |m| m.kind);
        let entry = out.entry(shared_key(text.clone(), named, kind, sha, side)).or_insert_with(|| Shared {
            label: text.clone(),
            count: 0,
            start: key.start,
            module: module.map_or_else(
                || "unknown".to_owned(),
                |m| if m.path.is_empty() { m.kind.to_owned() } else { m.path.clone() },
            ),
            sha256: module.and_then(|m| m.sha256.clone()),
        });
        entry.count = entry.count.saturating_add(counts.self_samples);
    }
    out
}

/// The most functions of a cross-build diff paired by their code: the hottest that no name pairs.
const MATCHED_BY_CODE: usize = 128;

/// The lowest code-match score that pairs two functions of different builds. The score adds the
/// points of the evidence two functions share (`crate::matching`), with no upper bound; a few
/// shared constants score below this, and a function removed in one build and an unrelated one
/// added in the other share that much by chance.
const MIN_CODE_SCORE: u64 = 100;

/// The function's own name in its symbol: the last path segment of a demangled Rust symbol
/// outside generic arguments (`clone` in `<T as Clone>::clone`), or a C symbol as it is. `None`
/// without a symbol, and for a C++ or MSVC symbol, which xref does not demangle.
fn own_name(image: &Image, address: u64) -> Option<String> {
    let index = image.symbols.binary_search_by_key(&address, |(va, _)| *va).ok()?;
    let symbol = &image.symbols.get(index)?.1;
    let text = match rustc_demangle::try_demangle(symbol) {
        Ok(demangled) => format!("{demangled:#}"),
        Err(_) if symbol.starts_with("_Z") || symbol.starts_with('?') => return None,
        Err(_) => symbol.clone(),
    };
    Some(without_suffix(last_segment(&text)).to_owned())
}

/// A name without the suffix the compiler gives a local copy of a function (`f.15569`,
/// `f.llvm.4211`, `f.cold`, `f.isra.0`): copies of one function in two builds keep one name.
pub(super) fn without_suffix(name: &str) -> &str {
    name.split_once('.').map_or(name, |(base, _)| base)
}

/// The last `::` segment of a demangled path outside generic arguments.
pub(super) fn last_segment(path: &str) -> &str {
    let bytes = path.as_bytes();
    let (mut depth, mut cut) = (0usize, 0);
    for (at, &byte) in bytes.iter().enumerate() {
        match byte {
            b'<' => depth += 1,
            // `->` in a function type is no closing bracket.
            b'>' if at == 0 || bytes[at - 1] != b'-' => depth = depth.saturating_sub(1),
            b':' if depth == 0 && bytes.get(at + 1) == Some(&b':') => cut = at + 2,
            _ => {}
        }
    }
    path.get(cut..).unwrap_or(path)
}

/// Whether the symbols of the two functions give them different names. Such a pair would say the
/// function was renamed, and shared library code, constants and callees cannot show that: names are
/// the stronger evidence, so the code matcher does not pair them (#344).
fn named_differently(image: &Image, before: u64, other: &Image, after: u64) -> bool {
    matches!((own_name(image, before), own_name(other, after)), (Some(a), Some(b)) if a != b)
}

#[allow(clippy::too_many_arguments, clippy::too_many_lines)] // Rendering keeps the two analyses and their matching policy together.
pub fn write(
    image: &Image,
    other: &Image,
    old: &Analysis,
    new: &Analysis,
    cross_build: bool,
    top: usize,
    json: bool,
    min_delta: f64,
    out: &mut dyn Write,
) -> Result<(), Box<dyn std::error::Error>> {
    if old.pt_aggregate.is_some() || new.pt_aggregate.is_some() {
        return Err("separate PT instruction diff is not yet supported".into());
    }
    if !(1..=128).contains(&top) {
        return Err("profile diff --top must be 1..=128".into());
    }
    // A heap snapshot weighs stacks by bytes and its leaf is the allocator (in libc): compare
    // the bytes under each target function (inclusive) rather than CPU self samples.
    // Weighted recordings (heap bytes, allocated or live bytes, off-CPU nanoseconds) compare the
    // weight under each target function (inclusive): their leaf is the allocator or the blocking
    // call, in libc. They compare only with the same measure: bytes allocated and bytes still live
    // are both bytes but not the same quantity, and CPU samples are neither.
    let off_cpu = old.header.event == super::sched::EVENT || new.header.event == super::sched::EVENT;
    let heap =
        off_cpu || super::heap::is_bytes_event(&old.header.event) || super::heap::is_bytes_event(&new.header.event);
    if heap && old.header.event != new.header.event {
        return Err(format!(
            "the two recordings measure different things ({} and {}); compare two of the same kind",
            old.header.event, new.header.event
        )
        .into());
    }
    let allocated = old.header.event == super::alloc::BYTES_EVENT;
    let target_counts = |analysis: &Analysis| -> BTreeMap<u64, u64> {
        analysis
            .aggregate
            .functions
            .iter()
            .filter_map(|(key, counts)| {
                (key.module == 1).then_some((key.start?, if heap { counts.total_period } else { counts.self_samples }))
            })
            .collect()
    };
    let total = |analysis: &Analysis| if heap { analysis.aggregate.total_period } else { analysis.aggregate.samples };
    let target_label = |image: &Image, analysis: &Analysis, start: u64| {
        label(image, &analysis.modules, FunctionKey { module: 1, start: Some(start) })
    };
    let old_counts = target_counts(old);
    let new_counts = target_counts(new);
    // Code matching decodes x86-64: arm64 builds pair functions by their symbol names only.
    let by_symbol = cross_build && (image.metadata.arm64 || other.metadata.arm64);
    let mut pairs = BTreeMap::new();
    if cross_build {
        // Two builds pair the functions their symbols name, using only names one function holds in
        // each build (file-local functions can share a name). Only symbols at function starts name
        // functions (others are labels inside one); a pair is kept when either side has samples, so
        // a function new in the profile shows its rise from 0.
        let unique = |image: &crate::image::Image| -> BTreeMap<String, Option<u64>> {
            let mut names: BTreeMap<String, Option<u64>> = BTreeMap::new();
            for (address, name) in &image.symbols {
                if image.function_at(*address).is_some_and(|range| range.start == *address) {
                    names.entry(name.clone()).and_modify(|slot| *slot = None).or_insert(Some(*address));
                }
            }
            names
        };
        let (before_names, after_names) = (unique(image), unique(other));
        for (name, before) in &before_names {
            if let (Some(before), Some(Some(after))) = (before, after_names.get(name))
                && (old_counts.contains_key(before) || new_counts.contains_key(after))
            {
                pairs.insert(*before, *after);
            }
        }
    }
    let by_name: BTreeSet<u64> = pairs.keys().copied().collect();
    // The hottest functions sampled before that no name pairs (a stripped build, a renamed
    // function) are matched by their code, heuristically, in one pass over both builds.
    let mut rest: Vec<(u64, u64)> = if cross_build && !by_symbol {
        old_counts.iter().filter(|(address, _)| !pairs.contains_key(*address)).map(|(&a, &c)| (a, c)).collect()
    } else {
        Vec::new()
    };
    rest.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let matching_truncated = rest.len() > MATCHED_BY_CODE;
    rest.truncate(MATCHED_BY_CODE);
    // The functions the code matcher was asked about: one it pairs with none is gone.
    let tried: BTreeSet<u64> = rest.iter().map(|(address, _)| *address).collect();
    let mut scores: BTreeMap<u64, u64> = BTreeMap::new();
    if !rest.is_empty() {
        let specs = rest.iter().map(|(address, _)| format!("{address:#x}")).collect::<Vec<_>>();
        let matches = crate::matching::match_many(image, other, &specs, crate::matching::MatchOptions::default())?;
        let mut used: BTreeSet<u64> = pairs.values().copied().collect();
        for result in matches {
            if !result.ambiguous
                && let Some(candidate) = result.selected
                && candidate.score >= MIN_CODE_SCORE
                && !named_differently(image, result.query.start, other, candidate.range.start)
                && used.insert(candidate.range.start)
            {
                pairs.insert(result.query.start, candidate.range.start);
                scores.insert(result.query.start, candidate.score);
            }
        }
    } else if !cross_build {
        for &address in old_counts.keys() {
            pairs.insert(address, address);
        }
    }
    let mut used = BTreeSet::new();
    let mut rows = Vec::new();
    // The functions sampled before, and those paired with one sampled only after (0% before).
    let mut before_side: BTreeMap<u64, u64> = old_counts;
    for (&address, target) in &pairs {
        if new_counts.contains_key(target) {
            before_side.entry(address).or_insert(0);
        }
    }
    for (&address, &count) in &before_side {
        let target = pairs.get(&address).copied();
        if let Some(target) = target {
            used.insert(target);
        }
        let before = percent(count, total(old));
        let after = percent(target.and_then(|target| new_counts.get(&target)).copied().unwrap_or(0), total(new));
        // A function the matcher found no counterpart for is gone: its share falls to 0%.
        let gone = target.is_none() && tried.contains(&address);
        rows.push(Row {
            before: Some(address),
            after: target,
            before_label: Some(target_label(image, old, address)),
            after_label: target.map(|target| target_label(other, new, target)),
            module: "target".to_owned(),
            before_percent: before,
            after_percent: after,
            delta_percent: (target.is_some() || gone).then_some(after - before),
            pairing: if gone {
                "only_before"
            } else if target.is_none() {
                "unmatched"
            } else if by_name.contains(&address) {
                "by_name"
            } else if cross_build {
                "heuristic"
            } else {
                "same_image"
            },
            score: scores.get(&address).copied(),
        });
    }
    // A function new in AFTER is new when every function sampled before was paired or tried.
    let all_tried = cross_build && !by_symbol && !matching_truncated;
    for (&address, &count) in &new_counts {
        if !used.contains(&address) {
            let after = percent(count, total(new));
            rows.push(Row {
                before: if cross_build { None } else { Some(address) },
                after: Some(address),
                before_label: (!cross_build).then(|| target_label(image, old, address)),
                after_label: Some(target_label(other, new, address)),
                module: "target".to_owned(),
                before_percent: 0.0,
                after_percent: after,
                delta_percent: if cross_build && !all_tried { None } else { Some(after) },
                pairing: if all_tried {
                    "only_after"
                } else if cross_build {
                    "unmatched"
                } else {
                    "same_image"
                },
                score: None,
            });
        }
    }
    // Libraries and the kernel are paired by the function name both reports print; a function
    // missing on one side is 0% there (memset at 65% before, gone after).
    let shared = !heap;
    if shared {
        let old_shared = shared_counts(old, image, 0);
        let mut new_shared = shared_counts(new, other, 1);
        for (key, before) in old_shared {
            let after = new_shared.remove(&key);
            let same_module =
                after.as_ref().is_some_and(|after| after.sha256.is_some() && after.sha256 == before.sha256);
            let (before_percent, after_percent) =
                (percent(before.count, total(old)), percent(after.as_ref().map_or(0, |a| a.count), total(new)));
            // A function with no counterpart has no samples there: its share is 0%, the change is
            // real (memset gone after a buffer stopped being zeroed), and the other side is `-`.
            rows.push(Row {
                before: before.start,
                after: after.as_ref().and_then(|a| a.start),
                before_label: Some(before.label),
                after_label: after.as_ref().map(|a| a.label.clone()),
                module: before.module,
                before_percent,
                after_percent,
                delta_percent: Some(after_percent - before_percent),
                pairing: match after {
                    None => "only_before",
                    Some(_) if same_module => "same_module",
                    Some(_) => "by_name",
                },
                score: None,
            });
        }
        for (_, after) in new_shared {
            let after_percent = percent(after.count, total(new));
            rows.push(Row {
                before: None,
                after: after.start,
                before_label: None,
                after_label: Some(after.label),
                module: after.module,
                before_percent: 0.0,
                after_percent,
                delta_percent: Some(after_percent),
                pairing: "only_after",
                score: None,
            });
        }
    }
    rows.retain(|row| row.delta_percent.is_none_or(|delta| delta.abs() >= min_delta));
    rows.sort_by(|a, b| {
        b.delta_percent
            .is_some()
            .cmp(&a.delta_percent.is_some())
            .then_with(|| b.delta_percent.unwrap_or(0.0).abs().total_cmp(&a.delta_percent.unwrap_or(0.0).abs()))
            .then(a.module.cmp(&b.module))
            .then(a.before.cmp(&b.before))
            .then(a.after.cmp(&b.after))
    });
    rows.truncate(top);
    // Every pair by name, or some by code too.
    let coded = pairs.len() > by_name.len();
    let named = !by_name.is_empty() && coded;
    let by_symbol = by_symbol || (!by_name.is_empty() && !coded);
    let note = if shared && by_symbol {
        "percentages are sample shares; target functions of the two builds are paired by unique symbol name; library and kernel functions are paired by name"
    } else if shared && named {
        "percentages are sample shares; target functions of the two builds are paired by unique symbol name, the rest by their code (heuristic); library and kernel functions are paired by name"
    } else if shared {
        "percentages are sample shares; cross-build target matches are heuristic; library and kernel functions are paired by name"
    } else if allocated {
        "percentages are shares of the bytes allocated under each target function; cross-build matches are heuristic; shared modules are omitted"
    } else if off_cpu {
        "percentages are off-CPU time shares under each target function; cross-build matches are heuristic; shared modules are omitted"
    } else {
        "percentages are live-byte shares under each target function; cross-build matches are heuristic; shared modules are omitted"
    };
    if json {
        serde_json::to_writer_pretty(
            &mut *out,
            &serde_json::json!({ "rows": rows, "matching_truncated": matching_truncated,
            "before_incomplete": old.aggregate.incomplete, "after_incomplete": new.aggregate.incomplete,
            "note": note }),
        )?;
        writeln!(out)?;
    } else {
        let share = if allocated {
            "allocated-byte share delta (bytes allocated under each function, callees included); shared modules omitted"
        } else if off_cpu {
            "off-CPU time share delta (time under each function, callees included); shared modules omitted"
        } else if heap {
            "live-byte share delta (bytes under each function, callees included); shared modules omitted"
        } else {
            "sample-share delta (self samples); libraries and the kernel paired by name"
        };
        let pairing = if by_symbol {
            "the two builds' functions are paired by unique symbol name"
        } else if named {
            "the two builds' functions are paired by unique symbol name, the rest by their code (heuristic)"
        } else {
            "cross-build target pairs are heuristic"
        };
        writeln!(out, "{share}; {pairing}")?;
        if matching_truncated {
            writeln!(
                out,
                "warning: code matching limited to the {MATCHED_BY_CODE} hottest old functions no symbol name pairs"
            )?;
        }
        for row in rows {
            let delta = row.delta_percent.map_or_else(|| "unknown".to_owned(), |value| format!("{value:+.2}%"));
            let change = format!("{:.2}% -> {:.2}%", row.before_percent, row.after_percent);
            let pairing =
                row.score.map_or_else(|| row.pairing.to_owned(), |score| format!("{}, score {score}", row.pairing));
            writeln!(out, "{delta:>8}  {change:<17} {} [{pairing}]", sides(&row))?;
        }
    }
    Ok(())
}

/// The function of a text diff row: one label when both sides print the same, else both.
fn sides(row: &Row) -> String {
    let side = |label: Option<&String>, address: Option<u64>| {
        label.cloned().or_else(|| address.map(|value| format!("{value:#x}"))).unwrap_or_else(|| "-".to_owned())
    };
    let (before, after) = (side(row.before_label.as_ref(), row.before), side(row.after_label.as_ref(), row.after));
    if before == after { before } else { format!("{before} -> {after}") }
}

#[cfg(test)]
mod tests {
    use super::{Row, sides};

    fn row(before: Option<u64>, after: Option<u64>, labels: (Option<&str>, Option<&str>)) -> Row {
        Row {
            before,
            after,
            before_label: labels.0.map(str::to_owned),
            after_label: labels.1.map(str::to_owned),
            module: "target".to_owned(),
            before_percent: 0.0,
            after_percent: 0.0,
            delta_percent: None,
            pairing: "heuristic",
            score: None,
        }
    }

    #[test]
    fn text_rows_print_names_once_when_both_sides_agree() {
        let same = row(Some(0x88150), Some(0x87f30), (Some("target:styled_cells"), Some("target:styled_cells")));
        assert_eq!(sides(&same), "target:styled_cells");
        let renamed = row(Some(0x10), Some(0x20), (Some("target:a"), Some("target:b")));
        assert_eq!(sides(&renamed), "target:a -> target:b");
        assert_eq!(sides(&row(Some(0x43_0060), None, (None, None))), "0x430060 -> -");
    }
}
