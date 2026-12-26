/*
 * XRef — Unity IL2CPP in stats and classes (#350)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! `stats` says what the metadata gave; `classes` lists the IL2CPP types with their fields (and
//! offsets, when the binary's metadata registration was found) and the methods with native code.

use std::io::Write;

use super::Il2Cpp;
use crate::commands::Res;

/// The `stats` lines of an image with IL2CPP metadata.
pub fn stats(il2cpp: &Il2Cpp, out: &mut dyn Write) -> Res {
    if let Some(error) = &il2cpp.error {
        writeln!(out, "IL2CPP metadata {}: {error}", il2cpp.path.display())?;
        return Ok(());
    }
    let metadata = &il2cpp.metadata;
    writeln!(
        out,
        "IL2CPP metadata version {} ({}): {} assemblies, {} types, {} methods, {} with native code named, {} generic instances named, {} fields{}, {} string literals ({} read through data slots)",
        metadata.version,
        il2cpp.path.display(),
        metadata.images.len(),
        metadata.types.len(),
        metadata.methods.len(),
        il2cpp.code.len(),
        il2cpp.generic_named,
        metadata.fields.len(),
        if il2cpp.offsets.is_some() { " with offsets" } else { "" },
        metadata.literals.len(),
        il2cpp.literal_slots.len(),
    )?;
    Ok(())
}

/// `xref classes` on an IL2CPP binary: each type whose name holds `pattern` (with `exact`, is it, in
/// full or without the namespace), with its fields and methods when asked.
pub fn classes(
    il2cpp: &Il2Cpp,
    pattern: Option<&str>,
    exact: bool,
    (methods, fields): (bool, bool),
    out: &mut dyn Write,
) -> Res {
    let metadata = &il2cpp.metadata;
    let mut code_of = std::collections::HashMap::new();
    for &(address, method) in &il2cpp.code {
        code_of.entry(method).or_insert(address);
    }
    let mut count = 0;
    for (index, ty) in metadata.types.iter().enumerate() {
        let name = metadata.type_name(index);
        let wanted = pattern.is_none_or(|pattern| {
            if exact { name == pattern || name.rsplit('.').next() == Some(pattern) } else { name.contains(pattern) }
        });
        if !wanted || name == "<Module>" {
            continue;
        }
        let kind = if ty.flags & 0x20 != 0 { "interface" } else { "class" };
        writeln!(
            out,
            "{name}  {kind}  token {:#010x}, {} fields, {} methods",
            ty.token,
            ty.fields.len(),
            ty.methods.len()
        )?;
        if fields {
            for (position, field) in ty.fields.clone().enumerate() {
                let Some(definition) = metadata.fields.get(field) else { continue };
                let offset = il2cpp
                    .offsets
                    .as_ref()
                    .and_then(|offsets| offsets.get(index)?.get(position).copied())
                    .map_or_else(String::new, |offset| format!("{offset:#x}  "));
                writeln!(out, "  field {:#010x}  {offset}{}", definition.token, definition.name)?;
            }
        }
        if methods {
            for method in ty.methods.clone() {
                let Some(definition) = metadata.methods.get(method) else { continue };
                let at = code_of.get(&method).map_or_else(|| "-".repeat(10), |address| format!("{address:#x}"));
                let modifier = if definition.flags & 0x10 != 0 { "static " } else { "" };
                writeln!(out, "  method {at}  {modifier}{}({} parameters)", definition.name, definition.parameters)?;
            }
        }
        count += 1;
    }
    writeln!(out, "{count} types")?;
    Ok(())
}
