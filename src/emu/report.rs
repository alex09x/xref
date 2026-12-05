/*
 * XRef — Text and JSON reports of `run`
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! The result of a case as text or as one JSON object (`schema_version` 1): the returned `rax`,
//! `rdx` and `xmm0`, or the stop with its call stack, plus the instruction count and the memory
//! written outside the stack.

use std::fmt::Write as _;
use std::io::Write;

use serde_json::{Value, json};

use super::stop::{Outcome, Stop};

pub const SCHEMA_VERSION: u32 = 1;

fn hex_bytes(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut text, byte| {
        let _ = write!(text, "{byte:02x}");
        text
    })
}

/// A float as a JSON number, or its name when JSON has no number for it.
fn float(value: f64) -> Value {
    serde_json::Number::from_f64(value).map_or_else(|| Value::String(format!("{value}")), Value::Number)
}

fn low64(value: u128) -> u64 {
    u64::try_from(value & u128::from(u64::MAX)).unwrap_or(0)
}

fn low32(value: u128) -> u32 {
    u32::try_from(value & u128::from(u32::MAX)).unwrap_or(0)
}

fn stop_json(stop: &Stop) -> Value {
    let frames: Vec<Value> = stop
        .frames
        .iter()
        .map(|frame| json!({"function": format!("{:#x}", frame.function), "call_site": frame.call_site.map(|at| format!("{at:#x}"))}))
        .collect();
    json!({
        "reason": stop.fault.reason.as_str(),
        "address": format!("{:#x}", stop.address),
        "instruction": stop.instruction,
        "detail": stop.fault.detail,
        "target": stop.fault.target.map(|at| format!("{at:#x}")),
        "frames": frames,
    })
}

pub fn json(outcome: &Outcome) -> Value {
    let writes: Vec<Value> = outcome
        .writes
        .iter()
        .map(|(addr, bytes)| json!({"address": format!("{addr:#x}"), "length": bytes.len(), "bytes": hex_bytes(bytes)}))
        .collect();
    let returned = outcome.returned.as_ref();
    let mut value = json!({
        "schema_version": SCHEMA_VERSION,
        "entry": format!("{:#x}", outcome.entry),
        "status": if returned.is_some() { "returned" } else { "stopped" },
        "instructions": outcome.steps,
        "rax": returned.map(|r| format!("{:#x}", r.rax)),
        "rdx": returned.map(|r| format!("{:#x}", r.rdx)),
        "xmm0": returned.map(|r| json!({
            "f64": float(f64::from_bits(low64(r.xmm0))),
            "f32": float(f64::from(f32::from_bits(low32(r.xmm0)))),
            "bits": format!("{:#x}", r.xmm0),
        })),
        "writes": null,
        "stop": outcome.stop.as_ref().map(stop_json),
    });
    // Moved in: `json!` would serialize a copy of every written byte's hex text.
    value["writes"] = Value::Array(writes);
    value
}

fn text(outcome: &Outcome, out: &mut dyn Write) -> std::io::Result<()> {
    if let Some(r) = &outcome.returned {
        writeln!(out, "returned after {} instructions", outcome.steps)?;
        writeln!(out, "rax   {:#018x}  {}  signed {}", r.rax, r.rax, r.rax.cast_signed())?;
        writeln!(out, "rdx   {:#018x}  {}  signed {}", r.rdx, r.rdx, r.rdx.cast_signed())?;
        let (f64_value, f32_value) = (f64::from_bits(low64(r.xmm0)), f32::from_bits(low32(r.xmm0)));
        writeln!(out, "xmm0  f64 {f64_value:?}  f32 {f32_value:?}  bits {:#x}", r.xmm0)?;
    }
    if let Some(stop) = &outcome.stop {
        writeln!(out, "stopped: {} at {:#x}  {}", stop.fault.reason.as_str(), stop.address, stop.instruction)?;
        if let Some(detail) = &stop.fault.detail {
            writeln!(out, "  detail {detail}")?;
        }
        if let Some(target) = stop.fault.target {
            writeln!(out, "  target {target:#x}")?;
        }
        for frame in &stop.frames {
            match frame.call_site {
                Some(site) => writeln!(out, "  in {:#x}  called from {site:#x}", frame.function)?,
                None => writeln!(out, "  in {:#x}  (entry)", frame.function)?,
            }
        }
        writeln!(out, "after {} instructions", outcome.steps)?;
    }
    for (addr, bytes) in &outcome.writes {
        writeln!(out, "write {addr:#x}  {} bytes  {}", bytes.len(), hex_bytes(bytes))?;
    }
    Ok(())
}

pub fn write(outcome: &Outcome, as_json: bool, out: &mut dyn Write) -> std::io::Result<()> {
    if as_json { writeln!(out, "{}", json(outcome)) } else { text(outcome, out) }
}
