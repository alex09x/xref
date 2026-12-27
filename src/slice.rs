/*
 * xref — Ultra blazing fast cross-references of an x86-64 ELF binary
 * Copyright (c) 2026 Alexander Panasenko
 *
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Backward program slice (`xref slice`): extracts the minimal set of pseudo-C statements,
//! referenced local declarations, and enclosing control conditions affecting a target.

use std::io::Write;
use std::ops::Range;

use crate::cli::hex_address;
use crate::commands::Res;
use crate::fields_c::apply_field_sugar;
use crate::graph::resolve;
use crate::image::Image;
use crate::locations::locations;
use crate::runtime::RuntimeMap;
use crate::slice_parse::{pure_decl_ident, strip_comment, target_hints_for_ip};

const SLICE_MARK: &str = "/* @xref_slice_target */";

mod closed;
mod control;
mod copies;
mod depend;
pub mod effects;
mod flow;
use closed::Closed;
use control::{Control, without_value};

pub mod field;

pub fn slice_fn(image: &Image, spec: &str, target: &str, use_fields: bool, out: &mut dyn Write) -> Res {
    slice_fn_with_mode(image, spec, target, use_fields, false, out)
}

pub fn slice_fn_with_mode(
    image: &Image,
    spec: &str,
    target: &str,
    use_fields: bool,
    keep_gotos: bool,
    out: &mut dyn Write,
) -> Res {
    let f = resolve(image, spec)?;
    let (locs, rt) = (locations(image), RuntimeMap::detect(image));
    let parsed_field = crate::slice_parse::FieldSliceTarget::parse(target);
    let (mark_ip, mark_targets) = if let Some(field_target) = &parsed_field {
        let targets = field::find_field_targets(image, &f, field_target)?;
        (None, Some(targets))
    } else {
        (hex_address(target).filter(|&ip| f.contains(&ip)), None)
    };
    let (_, raw_c) = crate::c::c_one_options(
        image,
        &locs,
        &rt,
        f.start,
        crate::c::COptions { mark_ip, mark_targets, keep_gotos, ..Default::default() },
    )?;
    let full_c = if use_fields { apply_field_sugar(image, &f, &raw_c) } else { raw_c };
    let q_low = target.trim().to_ascii_lowercase();
    let hints: Vec<String> = if parsed_field.is_some() {
        Vec::new()
    } else {
        mark_ip.map_or_else(
            || {
                let mut v = vec![q_low.clone()];
                if let Some(hex) = q_low.strip_prefix("0x") {
                    v.push(format!("_{hex}"));
                }
                v
            },
            |ip| target_hints_for_ip(image, &locs, &f, ip).into_iter().map(|s| s.to_ascii_lowercase()).collect(),
        )
    };
    if parsed_field.is_some() {
        // State the alias model instead of silently dropping accesses through other pointers.
        writeln!(
            out,
            "/* --to-field alias model: accesses through other pointers are kept as may-alias only at the same field offset (or with an index register); an interior pointer to the same object at a different offset is not tracked */"
        )?;
    }
    slice_rendered_c(&f, target, &hints, &full_c, out)
}

pub fn slice_rendered_c(f: &Range<u64>, target: &str, hints: &[String], full_c: &str, out: &mut dyn Write) -> Res {
    let lines: Vec<&str> = full_c.lines().collect();
    if lines.len() <= 2 {
        out.write_all(full_c.as_bytes())?;
        return Ok(());
    }
    let sig_idx = lines
        .iter()
        .position(|l| !l.starts_with(' ') && !l.starts_with("/*") && !l.starts_with('*') && l.ends_with(") {"))
        .unwrap_or(0);
    let (mut keep, mut matched_any) = (vec![false; lines.len()], false);
    (keep[sig_idx], keep[lines.len() - 1]) = (true, true);
    for (idx, &line) in lines.iter().enumerate().skip(sig_idx + 1).take(lines.len().saturating_sub(sig_idx + 2)) {
        if line.contains(SLICE_MARK) {
            (keep[idx], matched_any) = (true, true);
        }
    }
    if !matched_any {
        for (idx, &line) in lines.iter().enumerate().skip(sig_idx + 1).take(lines.len().saturating_sub(sig_idx + 2)) {
            let code = strip_comment(line);
            if !code.is_empty() && pure_decl_ident(code).is_none() {
                let low = code.to_ascii_lowercase();
                if hints.iter().any(|h| !h.is_empty() && low.contains(h)) {
                    (keep[idx], matched_any) = (true, true);
                }
            }
        }
    }
    if !matched_any {
        return Err(format!("slice target {target:?} not found in {:#x}..{:#x}", f.start, f.end).into());
    }
    let control = Control::new(&lines);
    let closed = Closed::new(&control, sig_idx, &mut keep);
    let types_only = closed.finish(&lines, &mut keep);

    let kept_cnt = keep.iter().filter(|&&k| k).count();
    writeln!(out, "/* slice of {:#x}..{:#x} -> {target} ({kept_cnt}/{} lines) */", f.start, f.end, lines.len())?;
    if !closed.objects.is_empty() {
        writeln!(out, "/* objects that its calls get: {} */", closed.objects.join(", "))?;
    }
    for (idx, &line) in lines.iter().enumerate() {
        if keep[idx] {
            let clean = line.replace(" /* @xref_slice_target */", "").replace(SLICE_MARK, "");
            let clean = if closed.without_result.contains(&idx) { without_value(&clean) } else { clean };
            // `u32 v_5 = 0;` whose value nothing in the slice reads: the variable keeps its type.
            let clean = match clean.split_once(" = ").filter(|_| types_only.contains(&idx)) {
                Some((declared, _)) => format!("{declared};"),
                None => clean,
            };
            let clean = control.terminate_sink(&lines, &keep, idx, clean);
            writeln!(out, "{clean}")?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
