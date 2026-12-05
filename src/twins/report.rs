/*
 * XRef — Twins report types and their text and JSON forms
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! What `xref twins` answers, printed as text rows or as JSON (`schema_version` 1).

use std::io::Write;

use serde::Serialize;

use crate::commands::Res;

fn hex(v: u64) -> String {
    format!("{v:#x}")
}

// `serialize_with` fixes these signatures to a reference of the field type.
#[allow(clippy::ref_option)]
fn hex_opt<S: serde::Serializer>(v: &Option<u64>, s: S) -> Result<S::Ok, S::Error> {
    match v {
        Some(v) => s.serialize_str(&hex(*v)),
        None => s.serialize_none(),
    }
}

#[allow(clippy::trivially_copy_pass_by_ref)]
fn hex_one<S: serde::Serializer>(v: &u64, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_str(&hex(*v))
}

fn hex_list<S: serde::Serializer>(v: &[u64], s: S) -> Result<S::Ok, S::Error> {
    s.collect_seq(v.iter().map(|v| hex(*v)))
}

/// Similarity of each evidence kind in 0..=1; absent when neither function has that kind.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Parts {
    pub locations: Option<f64>,
    pub strings: Option<f64>,
    pub classes: Option<f64>,
    pub cfg: Option<f64>,
    pub immediates: Option<f64>,
    pub callees: Option<f64>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct SetDiff {
    #[serde(serialize_with = "hex_list")]
    pub query_only: Vec<u64>,
    #[serde(serialize_with = "hex_list")]
    pub candidate_only: Vec<u64>,
}

#[derive(Clone, Debug, Serialize)]
pub struct CalleeDiff {
    #[serde(serialize_with = "hex_opt")]
    pub query: Option<u64>,
    #[serde(serialize_with = "hex_opt")]
    pub candidate: Option<u64>,
    /// `twin`, `query only` or `candidate only`.
    pub relation: &'static str,
    pub score: Option<f64>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Twin {
    #[serde(serialize_with = "hex_one")]
    pub start: u64,
    #[serde(serialize_with = "hex_one")]
    pub end: u64,
    pub score: f64,
    pub confidence: &'static str,
    pub confidence_reason: Option<String>,
    pub parts: Parts,
    pub block_delta: i64,
    pub callees: Vec<CalleeDiff>,
    pub immediates: SetDiff,
    pub displacements: SetDiff,
    /// The cross-build `match` score of the same pair, for reference.
    pub match_score: u64,
}

#[derive(Clone, Debug, Serialize)]
pub struct QueryInfo {
    #[serde(serialize_with = "hex_one")]
    pub start: u64,
    #[serde(serialize_with = "hex_one")]
    pub end: u64,
    pub instructions: usize,
    pub blocks: usize,
    pub edges: usize,
    pub locations: usize,
    pub strings: usize,
    pub immediates: usize,
    pub callees: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct Report {
    pub schema_version: u32,
    pub query: QueryInfo,
    /// `twins`, `no twins` or `too little evidence`.
    pub verdict: &'static str,
    pub confidence: &'static str,
    pub confidence_reason: Option<String>,
    pub min_score: f64,
    pub candidates_scored: usize,
    pub rejected_near_threshold: usize,
    pub near_window: f64,
    pub twins: Vec<Twin>,
    /// Candidates under `min_score` that hold every panic location of the query, one of them
    /// rare: the same source lines compiled to another shape.
    pub related: Vec<Twin>,
}

fn set_text(name: &str, d: &SetDiff) -> Option<String> {
    if d.query_only.is_empty() && d.candidate_only.is_empty() {
        return None;
    }
    let side = |v: &[u64]| v.iter().take(4).map(|v| hex(*v)).collect::<Vec<_>>().join(",");
    Some(format!("{name} -[{}] +[{}]", side(&d.query_only), side(&d.candidate_only)))
}

fn twin_line(t: &Twin) -> String {
    let mut fields = vec![format!("{:#x}..{:#x}  score {:.3}  {}", t.start, t.end, t.score, t.confidence)];
    if t.block_delta != 0 {
        fields.push(format!("blocks {:+}", t.block_delta));
    }
    for c in &t.callees {
        let side = |v: Option<u64>| v.map_or_else(|| "-".to_owned(), hex);
        fields.push(format!("call {}~{} ({})", side(c.query), side(c.candidate), c.relation));
    }
    fields.extend(set_text("imms", &t.immediates));
    fields.extend(set_text("disps", &t.displacements));
    if let Some(reason) = &t.confidence_reason {
        fields.push(format!("({reason})"));
    }
    fields.join("  ")
}

pub fn write_text(r: &Report, out: &mut dyn Write) -> Res {
    let q = &r.query;
    writeln!(
        out,
        "query {:#x}..{:#x}  instructions {}  blocks {}  edges {}  locations {}  strings {}  immediates {}  callees {}",
        q.start, q.end, q.instructions, q.blocks, q.edges, q.locations, q.strings, q.immediates, q.callees
    )?;
    if r.verdict == "too little evidence" {
        writeln!(out, "too little evidence: {}", r.confidence_reason.as_deref().unwrap_or(""))?;
        return Ok(());
    }
    match &r.confidence_reason {
        Some(reason) => writeln!(out, "confidence {}: {reason}", r.confidence)?,
        None => writeln!(out, "confidence {}", r.confidence)?,
    }
    for t in &r.twins {
        writeln!(out, "  {}", twin_line(t))?;
    }
    if !r.related.is_empty() {
        writeln!(out, "related:")?;
    }
    for t in &r.related {
        writeln!(out, "  {}", twin_line(t))?;
    }
    writeln!(
        out,
        "{} twins; {} related; {} candidates rejected within {:.2} under the threshold {:.2}; {} candidates scored",
        r.twins.len(),
        r.related.len(),
        r.rejected_near_threshold,
        r.near_window,
        r.min_score,
        r.candidates_scored
    )?;
    Ok(())
}

pub fn write_json(r: &Report, out: &mut dyn Write) -> Res {
    serde_json::to_writer_pretty(&mut *out, r)?;
    writeln!(out)?;
    Ok(())
}
