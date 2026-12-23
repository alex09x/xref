/*
 * XRef — serde type shapes: field order, optional fields, skipped fields and enum tagging
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! `schema [ROOT] [--diff OTHER_BIN] [--json]`: the shape serde gives the types of a stripped
//! Rust binary, read from what `#[derive(Deserialize)]` and `#[derive(Serialize)]` leave in it.
//! With a root, the tree of types it goes on to read; without one, every type.

pub mod catalog;
mod code;
pub mod diff;
pub mod dispatch;
pub mod enums;
mod expect;
mod fields;
mod guard;
mod identify;
pub mod index;
pub mod model;
mod render;
mod serialize;
mod sites;
mod strings;
mod value;
mod values;

use std::collections::{HashMap, HashSet, VecDeque};
use std::io::Write;
use std::path::Path;

use catalog::{Catalog, Root};
use model::Type;

use crate::commands::Res;
use crate::image::Image;

/// Version of the JSON this command prints.
const SCHEMA_VERSION: u32 = 1;
/// Types printed under the roots of one query.
const MAX_TYPES: usize = 400;
/// Roots printed for one query.
const MAX_ROOTS: usize = 16;

pub struct Options<'a> {
    pub root: Option<&'a str>,
    pub diff: Option<&'a Path>,
    pub json: bool,
}

/// The types to show, each with its depth under a root.
struct Shown {
    roots: Vec<Root>,
    /// `(index into the catalog, depth)`, a root first and then what it reads.
    types: Vec<(usize, usize)>,
    /// More types are read than are shown.
    truncated: bool,
}

/// The roots and everything they read, each type once, at its least depth: at most `limit`
/// types.
fn tree(catalog: &Catalog<'_>, roots: Vec<Root>, limit: usize) -> Shown {
    let mut seen: HashSet<usize> = roots.iter().map(|root| root.at).collect();
    let mut kids: HashMap<usize, Vec<usize>> = HashMap::new();
    let mut pending: VecDeque<usize> = roots.iter().map(|root| root.at).collect();
    let mut truncated = false;
    while let Some(at) = pending.pop_front() {
        for child in catalog.children(at) {
            if seen.contains(&child) {
                continue;
            }
            if seen.len() >= limit {
                truncated = true;
                break;
            }
            seen.insert(child);
            kids.entry(at).or_default().push(child);
            pending.push_back(child);
        }
    }
    let mut types = Vec::with_capacity(seen.len());
    let mut stack: Vec<(usize, usize)> = roots.iter().rev().map(|root| (root.at, 0)).collect();
    while let Some((at, depth)) = stack.pop() {
        types.push((at, depth));
        stack.extend(kids.get(&at).into_iter().flatten().rev().map(|child| (*child, depth + 1)));
    }
    Shown { roots, types, truncated }
}

/// The types `root` names and what they read, or every type without one. A listing is `capped`;
/// a comparison is not, or a type past the cap in one build only would look added or removed.
fn select(catalog: &Catalog<'_>, root: Option<&str>, capped: bool) -> Shown {
    let Some(query) = root else {
        let types = (0..catalog.types.len()).map(|at| (at, 0)).collect();
        return Shown { roots: Vec::new(), types, truncated: false };
    };
    let mut roots = catalog.roots(query);
    let truncated = capped && roots.len() > MAX_ROOTS;
    if capped {
        roots.truncate(MAX_ROOTS);
    }
    let mut shown = tree(catalog, roots, if capped { MAX_TYPES } else { usize::MAX });
    shown.truncated |= truncated;
    shown
}

/// The types of `other` named as the roots `shown` has in `catalog`, and what they read. An
/// address belongs to one binary, so the other build is asked for the types it leads to here.
fn counterparts(catalog: &Catalog<'_>, shown: &Shown, other: &Catalog<'_>) -> Shown {
    let mut roots: Vec<Root> = Vec::new();
    for root in &shown.roots {
        for at in other.named(&catalog.types[root.at].name) {
            if !roots.iter().any(|known| known.at == at) {
                roots.push(Root { at, why: root.why.clone() });
            }
        }
    }
    tree(other, roots, usize::MAX)
}

fn unknown_root(catalog: &Catalog<'_>, query: &str) -> Box<dyn std::error::Error> {
    if catalog.types.is_empty() {
        return "no serde visitor of a struct or an enum was found in this binary".into();
    }
    let close = catalog.suggestions(query);
    let hint = if close.is_empty() { String::new() } else { format!("; close names: {}", close.join(", ")) };
    format!("no type, variant or field is named {query:?}{hint}").into()
}

fn print_types(catalog: &Catalog<'_>, shown: &Shown, json: bool, out: &mut dyn Write) -> Res {
    if json {
        let types: Vec<serde_json::Value> = shown
            .types
            .iter()
            .map(|(at, depth)| {
                let mut value = serde_json::to_value(&catalog.types[*at])?;
                value["depth"] = serde_json::json!(depth);
                Ok(value)
            })
            .collect::<Result<_, serde_json::Error>>()?;
        let roots: Vec<serde_json::Value> = shown
            .roots
            .iter()
            .map(|root| serde_json::json!({ "type": catalog.types[root.at].name, "why": root.why }))
            .collect();
        let report = serde_json::json!({
            "schema_version": SCHEMA_VERSION,
            "roots": roots,
            "types": types,
            "truncated": shown.truncated,
        });
        writeln!(out, "{}", serde_json::to_string_pretty(&report)?)?;
        return Ok(());
    }
    for (at, depth) in &shown.types {
        if let Some(root) = shown.roots.iter().find(|root| root.at == *at && *depth == 0) {
            writeln!(out, "root: {}", root.why)?;
        }
        render::text(&catalog.types[*at], *depth, out)?;
    }
    if shown.truncated {
        writeln!(
            out,
            "more types are read than the {MAX_TYPES} types and {MAX_ROOTS} roots shown: name a narrower root"
        )?;
    }
    writeln!(out, "{} type{}", shown.types.len(), model::plural(shown.types.len()))?;
    Ok(())
}

fn print_diff(this: &[&Type], other: &[&Type], json: bool, out: &mut dyn Write) -> Res {
    let changes = diff::diff(this, other);
    if json {
        let report = serde_json::json!({
            "schema_version": SCHEMA_VERSION,
            "this": { "types": this.len() },
            "other": { "types": other.len() },
            "changes": changes,
        });
        writeln!(out, "{}", serde_json::to_string_pretty(&report)?)?;
        return Ok(());
    }
    let mut heading: Option<(&str, model::Kind)> = None;
    for change in &changes {
        if heading != Some((change.name.as_str(), change.kind)) {
            heading = Some((change.name.as_str(), change.kind));
            writeln!(out, "{} {}", change.kind.label(), change.name)?;
        }
        writeln!(out, "  {}", change.line())?;
    }
    writeln!(
        out,
        "{} change{} between this binary ({} type{}) and the other ({} type{})",
        changes.len(),
        model::plural(changes.len()),
        this.len(),
        model::plural(this.len()),
        other.len(),
        model::plural(other.len()),
    )?;
    Ok(())
}

pub fn schema(image: &Image, options: &Options<'_>, out: &mut dyn Write) -> Res {
    let catalog = Catalog::new(image);
    let shown = select(&catalog, options.root, options.diff.is_none());
    let Some(other_path) = options.diff else {
        if let (Some(query), true) = (options.root, shown.types.is_empty()) {
            return Err(unknown_root(&catalog, query));
        }
        return print_types(&catalog, &shown, options.json, out);
    };
    let other_image = crate::arm64::x86_64(Image::load(other_path)?, other_path)?;
    let other_catalog = Catalog::new(&other_image);
    let by_address = options.root.is_some_and(|root| crate::cli::hex_address(root).is_some());
    let other_shown = if by_address {
        counterparts(&catalog, &shown, &other_catalog)
    } else {
        select(&other_catalog, options.root, false)
    };
    if let (Some(query), true, true) = (options.root, shown.types.is_empty(), other_shown.types.is_empty()) {
        return Err(unknown_root(&catalog, query));
    }
    let this: Vec<&Type> = shown.types.iter().map(|(at, _)| &catalog.types[*at]).collect();
    let other: Vec<&Type> = other_shown.types.iter().map(|(at, _)| &other_catalog.types[*at]).collect();
    print_diff(&this, &other, options.json, out)
}
