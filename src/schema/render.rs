/*
 * XRef — serde type shapes: the text form of a type
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

use std::io::{self, Write};

use super::model::{Field, Kind, Payload, Presence, Type, Unplaced, Variant, plural};
use super::value::Value;

/// Columns kept for the value of a field: a longer one runs over.
const MAX_HELD: usize = 32;

/// What a field holds, in words.
fn held(value: Option<&Value>) -> String {
    value.map_or_else(|| "?".to_owned(), Value::label)
}

/// What the serializer does with a field, in words.
pub const fn serialized(skipped: Option<bool>) -> &'static str {
    match skipped {
        Some(true) => "left out by the serializer under a condition",
        Some(false) => "always written by the serializer",
        None => "",
    }
}

/// What the serializer does with a field, as the last part of a line; empty when not known.
fn written(skipped: Option<bool>) -> String {
    skipped.map_or_else(String::new, |_| format!(", {}", serialized(skipped)))
}

/// One field in words, as the diff shows it.
pub fn field_line(field: &Field, named: bool) -> String {
    let name = if named { format!(" {}:", field.name.as_deref().unwrap_or("?")) } else { String::new() };
    let map = if named { format!(", map {}", field.in_map.label()) } else { String::new() };
    let value = field.value.as_ref().map_or_else(String::new, |value| format!(" {},", value.label()));
    let sequence = field.in_sequence.label();
    format!("[{}]{name}{value} sequence {sequence}{map}{}", field.index, written(field.skipped_on_serialize))
}

/// One field whose position is not known, in words.
pub fn unplaced_line(field: &Unplaced) -> String {
    let value = field.value.as_ref().map_or_else(String::new, |value| format!(" {},", value.label()));
    format!("[?] {}:{value} map {}{}", field.name, field.in_map.label(), written(field.skipped_on_serialize))
}

/// What a variant carries, in words: a variant without a visitor of its own whose arm reads a
/// type is a newtype of that type.
fn carried(variant: &Variant) -> String {
    let carried = match (&variant.payload, variant.reads.as_slice()) {
        (payload, []) => payload.label(),
        (Payload::UnitOrNewtype, reads) => format!("newtype of {}", reads.join(" or ")),
        (payload, reads) => format!("{}, reads {}", payload.label(), reads.join(", ")),
    };
    if variant.expects.is_empty() {
        return carried;
    }
    let texts: Vec<&str> = variant.expects.iter().map(|expect| expect.text.as_str()).collect();
    format!("{carried}; its arm expects {}", texts.join(", "))
}

/// One variant in words, as the diff shows it.
pub fn variant_line(variant: &Variant) -> String {
    let index = variant.index.map_or_else(|| "?".to_owned(), |index| index.to_string());
    let name = variant.name.as_deref().or(variant.ident.as_deref()).unwrap_or("?");
    // A variant renamed on the wire (`#[serde(rename = "l")]`) also shows its Rust identifier.
    let renamed = match (&variant.name, &variant.ident) {
        (Some(wire), Some(ident)) if super::expect::normalized(wire) != super::expect::normalized(ident) => {
            format!(" ({ident})")
        }
        _ => String::new(),
    };
    format!("[{index}] {name}{renamed}: {}", carried(variant))
}

/// The heading of a type: its kind, name, size and tier.
pub fn heading(found: &Type) -> String {
    let size = if found.kind == Kind::Enum {
        format!("{} variant{}", found.variants.len(), plural(found.variants.len()))
    } else {
        format!("{} field{}", found.fields.len(), plural(found.fields.len()))
    };
    let tagging = found.tagging.as_ref().map_or_else(String::new, |tagging| format!("  {}", tagging.label()));
    format!("{} {}  {size}{tagging}  ({})", found.kind.label(), found.name, found.confidence.label())
}

fn fields(found: &Type, pad: &str, out: &mut dyn Write) -> io::Result<()> {
    let named = matches!(found.kind, Kind::Struct | Kind::StructVariant);
    let width = found.fields.iter().filter_map(|field| field.name.as_ref()).map(String::len).max().unwrap_or(1);
    let values = found.fields.iter().map(|field| &field.value).chain(found.unplaced.iter().map(|field| &field.value));
    let holds = values.map(|value| held(value.as_ref()).chars().count()).max().unwrap_or(1).min(MAX_HELD);
    let wide = |presence: Presence| format!("{:<8}", presence.label());
    for field in &found.fields {
        let name = if named { format!("{:<width$}  ", field.name.as_deref().unwrap_or("?")) } else { String::new() };
        let map = if named { format!("  map {}", wide(field.in_map)) } else { String::new() };
        let sequence = wide(field.in_sequence);
        let line = format!(
            "{pad}  {:>2}  {name}{:<holds$}  sequence {sequence}{map}  {}",
            field.index,
            held(field.value.as_ref()),
            serialized(field.skipped_on_serialize)
        );
        writeln!(out, "{}", line.trim_end())?;
    }
    for field in &found.unplaced {
        let line = format!(
            "{pad}   ?  {:<width$}  {:<holds$}  map {}  {}",
            field.name,
            held(field.value.as_ref()),
            wide(field.in_map),
            serialized(field.skipped_on_serialize)
        );
        writeln!(out, "{}", line.trim_end())?;
    }
    Ok(())
}

fn variants(found: &Type, pad: &str, out: &mut dyn Write) -> io::Result<()> {
    let shown = |variant: &Variant| variant.name.clone().unwrap_or_else(|| "-".to_owned());
    let width = found.variants.iter().map(|variant| shown(variant).len()).max().unwrap_or(1);
    for variant in &found.variants {
        let index = variant.index.map_or_else(|| "?".to_owned(), |index| index.to_string());
        let own = variant.ident.as_ref().map_or_else(String::new, |ident| format!("  {}::{ident}", found.name));
        let line = format!("{pad}  {index:>2}  {:<width$}  {}{own}", shown(variant), carried(variant));
        writeln!(out, "{}", line.trim_end())?;
    }
    Ok(())
}

/// Print one type, indented by `depth` levels.
pub fn text(found: &Type, depth: usize, out: &mut dyn Write) -> io::Result<()> {
    let pad = "  ".repeat(depth);
    writeln!(out, "{pad}{}", heading(found))?;
    fields(found, &pad, out)?;
    variants(found, &pad, out)?;
    if let Some(order) = found.order {
        writeln!(out, "{pad}  order: {}", order.label())?;
    }
    if !found.evidence.is_empty() {
        let cited: Vec<String> =
            found.evidence.iter().map(|evidence| format!("{} {:#x}", evidence.what, evidence.address)).collect();
        writeln!(out, "{pad}  evidence: {}", cited.join(", "))?;
    }
    for note in &found.notes {
        writeln!(out, "{pad}  note: {note}")?;
    }
    Ok(())
}
