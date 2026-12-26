/*
 * xref — Ultra blazing fast cross-references of an x86-64 ELF binary
 * Copyright (c) 2026 Alexander Panasenko
 *
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! The accesses and addresses of one line of pseudo-C through a base whose value is known, by the
//! names of the fields there. An access that is not as wide as the field keeps its cast:
//! `*(u64 *)(&ptr_1->Side) = 0` writes the fields behind `Side` too (#458).

use super::access::{address, chain_len, deref, is_word};
use super::record_paths::Name;
use super::typed::{At, Local, Types, Value};

/// Bytes of a value of the type an access casts to.
fn cast_width(ty: &str) -> Option<u64> {
    Some(match ty {
        "u8" | "i8" => 1,
        "u16" | "i16" => 2,
        "u32" | "i32" | "f32" => 4,
        "u64" | "i64" | "f64" => 8,
        "u128" => 16,
        _ => return None,
    })
}

/// The access `*(T *)(...)` at the start of `access` as one of the field `name` of `base`.
fn read_as(access: &str, base: &str, name: &Name) -> String {
    let ty = access.strip_prefix("*(").and_then(|rest| rest.split_once(" *)(")).map_or("", |(ty, _)| ty);
    if name.is_whole(cast_width(ty)) {
        format!("{base}->{}", name.text)
    } else {
        format!("*({ty} *)(&{base}->{})", name.text)
    }
}

/// `line` with every `*(T *)(BASE + OFF)` read and every `BASE + OFF` address whose BASE's value
/// names OFF written by name; none when nothing changes.
pub(super) fn rewrite_line(line: &str, types: &mut Types<'_>, local: &Local<'_>) -> Option<String> {
    let mut out = String::with_capacity(line.len());
    let mut copied = 0;
    let mut changed = false;
    let mut from = 0;
    while let Some(found) = line[from..].find(" + ") {
        let plus = from + found;
        from = plus + 3;
        // A read: `*(T *)(BASE + OFF)`, BASE starting after the cast's `)(`.
        let read = line[..plus].rfind("*(").filter(|&start| start >= copied).and_then(|start| {
            let (base, offset, end) = deref(&line[start..])?;
            (start + end > plus).then_some((start, base, offset, end))
        });
        if let Some((start, base, offset, end)) = read {
            let Some(At::Value(value)) = types.place(base, local) else { continue };
            let Some(name) = types.name_in(value, offset) else { continue };
            out.push_str(&line[copied..start]);
            out.push_str(&read_as(&line[start..], base, &name));
            copied = start + end;
            from = copied;
            changed = true;
            continue;
        }
        // An address: `(BASE + OFF)`, or `BASE + OFF` as an argument or an assigned value.
        let Some((start, end, base, offset)) = address(line, plus).filter(|&(start, ..)| start >= copied) else {
            continue;
        };
        let Some(At::Value(value)) = types.place(base, local) else { continue };
        let Some((name, _)) = types.address_in(value, offset).filter(|(name, _)| !name.contains("f_")) else {
            continue;
        };
        out.push_str(&line[copied..start]);
        out.push('&');
        out.push_str(base);
        out.push_str("->");
        out.push_str(&name);
        copied = end;
        from = copied;
        changed = true;
    }
    out.push_str(&line[copied..]);
    changed.then_some(out)
}

/// `line` with every `*(T *)(BASE)` read whose BASE holds the address of a record as its first
/// field; none when nothing changes. At the start of an object stands its VMT.
pub(super) fn first_fields(line: &str, types: &mut Types<'_>, local: &Local<'_>) -> Option<String> {
    let mut out = String::with_capacity(line.len());
    let mut copied = 0;
    for (start, _) in line.match_indices("*(") {
        let Some(at) = line[start..].find(" *)(").map(|at| start + at + 4) else { break };
        let base = &line[at..at + chain_len(&line[at..])];
        let cast = &line[start + 2..at - 4];
        let end = at + base.len();
        if start < copied || base.is_empty() || !cast.bytes().all(is_word) || !line[end..].starts_with(')') {
            continue;
        }
        let Some(At::Value(value @ Value::Record(_))) = types.place(base, local) else { continue };
        let Some(name) = types.name_in(value, 0).filter(|name| name.text != "f_0" && !name.text.ends_with(".f_0"))
        else {
            continue;
        };
        out.push_str(&line[copied..start]);
        out.push_str(&read_as(&line[start..], base, &name));
        copied = end + 1;
    }
    (copied > 0).then(|| out + &line[copied..])
}
