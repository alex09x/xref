/*
 * XRef Code — First-contact binary triage, confidence mapping, and evidence hashing
 * Copyright (c) 2026 Alexander Panasenko
 *
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

use std::collections::BTreeSet;
use std::fmt::Write as _;

use serde_json::json;
use sha2::{Digest, Sha256};

use super::agentic_types::{Confidence, DebugInfoSummary, EmbeddedDepsSummary, RecommendedQuery, TriageSummary};
use super::types::{Data, Query};
use crate::image::Image;
use crate::locations::locations;
use crate::provenance::{detect_language, inspect};

/// A request that only names its operation's fields.
fn request(fields: serde_json::Value) -> serde_json::Map<String, serde_json::Value> {
    if let serde_json::Value::Object(fields) = fields { fields } else { serde_json::Map::new() }
}

/// The largest function a `card` is suggested for without an entry point: its card stays small.
const MAX_SUGGESTED_CARD_BYTES: u64 = 0x1_0000;

/// What is worth asking next, by whether the image names its `dependencies` and was `located`: has
/// source locations.
fn recommended(image: &Image, dependencies: bool, located: bool) -> Vec<RecommendedQuery> {
    // Where no card reads the code (32-bit x86, IL), its text does.
    let (operation, entry, largest) = if image.metadata.i386 || image.metadata.dotnet.is_some() {
        ("c", "read_entry_function_code", "read_largest_function_code")
    } else {
        ("card", "summarize_entry_function_card", "summarize_largest_function_card")
    };
    let mut recommended_queries = Vec::new();
    if dependencies {
        recommended_queries.push(RecommendedQuery {
            reason: "inspect_embedded_dependency_manifest",
            request: request(json!({"operation": "dependencies", "page": {"limit": 50}})),
        });
    }
    if located {
        recommended_queries.push(RecommendedQuery {
            reason: "map_recovered_rust_source_files",
            request: request(json!({"operation": "files", "page": {"limit": 50}})),
        });
    }
    if let Some(entry_fn) = image.metadata.entry.and_then(|e| image.function_at(e)) {
        recommended_queries.push(RecommendedQuery {
            reason: entry,
            request: request(json!({"operation": operation, "address": format!("{:#x}", entry_fn.start)})),
        });
    } else if let Some(biggest) =
        image.functions.iter().filter(|f| f.end - f.start <= MAX_SUGGESTED_CARD_BYTES).max_by_key(|f| f.end - f.start)
    {
        recommended_queries.push(RecommendedQuery {
            reason: largest,
            request: request(json!({"operation": operation, "address": format!("{:#x}", biggest.start)})),
        });
    }
    if image.symbols.is_empty() && !located {
        recommended_queries.push(RecommendedQuery {
            reason: "anchor_stripped_binary_via_diagnostic_strings",
            request: request(json!({"operation": "strings", "text": "error"})),
        });
    } else if !image.functions.is_empty() {
        recommended_queries.push(RecommendedQuery {
            reason: "search_functions_by_multi_predicate_filter",
            request: request(json!({"operation": "find", "size": "256..4096", "page": {"limit": 20}})),
        });
    }
    recommended_queries
}

/// Build the auto-triage summary and optional packer warning for `Query::Info`.
#[must_use]
pub fn build_triage(image: &Image) -> (TriageSummary, Vec<&'static str>) {
    let locs = locations(image);
    let unique_files: BTreeSet<&str> = locs.iter().map(|l| l.file.as_str()).collect();
    let prov = inspect(image);
    let debug = image.metadata.debug_info.as_ref();
    let mut language = detect_language(image, locs.len(), &prov);
    // DWARF names the language of a binary whose names it gave.
    if language == "c_or_native"
        && let Some(named) = debug.and_then(crate::debug_info::Summary::language).filter(|l| *l != "unknown")
    {
        language = named;
    }
    if image.metadata.dotnet.is_some() {
        language = "dotnet";
    }
    // A binary named by its DWARF is not stripped: `debug_info` says where the names came from.
    let stripped = image.symbols.is_empty();

    let embedded_dependencies = if let Some(rust) = &prov.rust_audit {
        Some(EmbeddedDepsSummary {
            ecosystem: "rust",
            root_package: rust.root_name.clone(),
            root_version: rust.root_version.clone(),
            go_version: None,
            count: rust.packages.len(),
        })
    } else {
        prov.go_build.as_ref().map(|go| {
            let (root_package, root_version) = go
                .main_module
                .as_ref()
                .map_or_else(|| (go.path.clone(), None), |(m, v)| (Some(m.clone()), Some(v.clone())));
            EmbeddedDepsSummary {
                ecosystem: "go",
                root_package,
                root_version,
                go_version: Some(go.go_version.clone()),
                count: go.deps.len(),
            }
        })
    };

    let high_entropy_executable = !prov.high_entropy_executable.is_empty();
    let mut warnings = Vec::new();
    if high_entropy_executable {
        warnings.push("high_entropy_executable_possible_packer");
    }

    let recommended_queries = recommended(image, embedded_dependencies.is_some(), !locs.is_empty());

    (
        TriageSummary {
            language,
            stripped,
            panic_locations: locs.len(),
            source_files: unique_files.len(),
            build_id: prov.build_id,
            toolchains: prov.toolchains,
            embedded_dependencies,
            high_entropy_executable,
            recommended_queries,
            debug_info: debug.map(|summary| DebugInfoSummary {
                function_names: "dwarf",
                units: summary.units,
                functions: summary.functions,
                languages: summary.languages.iter().map(|(name, count)| ((*name).to_owned(), *count)).collect(),
                producer: summary.producer.clone(),
            }),
        },
        warnings,
    )
}

/// Map each structured query operation to its epistemic confidence tier.
#[must_use]
pub const fn query_confidence(query: &Query) -> Confidence {
    match query {
        Query::Info { .. }
        | Query::Strings { .. }
        | Query::Function { .. }
        | Query::Asm { .. }
        | Query::Dependencies { .. }
        | Query::Files { .. }
        | Query::Data { .. } => Confidence::Observed,
        Query::Refs { .. }
        | Query::Calls { .. }
        | Query::Callers { .. }
        | Query::Symbolize { .. }
        | Query::Find { .. }
        | Query::Where { .. }
        | Query::Callargs { .. } => Confidence::Derived,
        Query::CallContext { .. }
        | Query::Investigate { .. }
        | Query::FieldOrigin { .. }
        | Query::C { .. }
        | Query::Field { .. }
        | Query::Slice { .. }
        | Query::Card { .. }
        | Query::Layout { .. }
        | Query::Origin { .. } => Confidence::Inferred,
    }
}

/// Compute a deterministic, verifiable citation digest (`ev_<16 hex>`) over image identity + operation + data.
#[must_use]
pub fn compute_evidence_id(image_sha256: &str, operation: &str, data: &Data) -> Option<String> {
    let encoded = serde_json::to_vec(data).ok()?;
    let mut hasher = Sha256::new();
    hasher.update(b"xref:evidence:v1\0");
    hasher.update(image_sha256.as_bytes());
    hasher.update(b"\0");
    hasher.update(operation.as_bytes());
    hasher.update(b"\0");
    hasher.update(&encoded);
    let digest = hasher.finalize();
    let mut id = String::with_capacity(19);
    id.push_str("ev_");
    for &byte in &digest[..8] {
        let _ = write!(id, "{byte:02x}");
    }
    Some(id)
}
