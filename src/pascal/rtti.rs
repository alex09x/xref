/*
 * XRef — Free Pascal class RTTI: unit name and published properties (#276)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! `TTypeInfo` of a class: kind, name, then `TTypeData` (`ClassType`, `ParentInfoRef`, `PropCount`,
//! `UnitName`) and the class's own properties: a count, then packed `TPropInfo` records
//! (`PropTypeRef`, `GetProc`, `SetProc`, `StoredProc`, `Index`, `Default`, `NameIndex`, `PropProcs`,
//! `Name`). Free Pascal 3.3 puts an attribute table before `ClassType` and more before each
//! property's name; both are found by what must follow them.

use super::Property;
use crate::image::Image;

/// `ptField`: a getter or setter that is a field, its offset in place of a code pointer.
const PT_FIELD: u8 = 0;
/// Bytes of a `TPropInfo` before its name.
const PROP_HEAD: u64 = 43;
/// The most bytes a compiler adds between `PropProcs` and the name.
const MAX_GAP: u64 = 32;

/// A Pascal short string at `va` (a length byte, then the text) that is an identifier.
pub fn short_string(image: &Image, va: u64) -> Option<String> {
    let len = *image.read(va, 1)?.first()?;
    if len == 0 {
        return None;
    }
    let text = std::str::from_utf8(image.read(va + 1, usize::from(len))?).ok()?;
    let identifier = text.chars().next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && text.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    identifier.then(|| text.to_owned())
}

/// The unit and own published properties of the class at `vmt`, from its RTTI at `type_info`.
pub fn class_data(image: &Image, vmt: u64, type_info: u64, name: &str) -> Option<(Option<String>, Vec<Property>)> {
    let base = type_info + 2 + name.len() as u64;
    // `ClassType` points back at the VMT, right after the name or after an attribute table.
    let data = [0, 8].into_iter().map(|skip| base + skip).find(|&at| image.read_u64(at) == Some(vmt))?;
    let unit_at = data + 18;
    let unit = short_string(image, unit_at);
    let table = unit_at + 1 + u64::from(*image.read(unit_at, 1)?.first()?);
    let count = u16::from_le_bytes(image.read(table, 2)?.try_into().ok()?);
    let properties = (0..=MAX_GAP).find_map(|gap| properties(image, table + 2, count, gap))?;
    Some((unit, properties))
}

/// `count` properties from `at`, each with `gap` bytes before its name; none unless every name
/// reads.
fn properties(image: &Image, mut at: u64, count: u16, gap: u64) -> Option<Vec<Property>> {
    let mut found = Vec::with_capacity(usize::from(count));
    for _ in 0..count {
        let get = image.read_u64(at + 8)?;
        let set = image.read_u64(at + 16)?;
        let procs = *image.read(at + 42, 1)?.first()?;
        // A name read from inside the gap is empty or not an identifier, so the smallest gap that
        // reads every name is the layout.
        let name_at = at + PROP_HEAD + gap;
        let name = short_string(image, name_at)?;
        let field = |kind: u8, value: u64| (kind == PT_FIELD && value < super::MAX_INSTANCE).then_some(value);
        found.push(Property { read: field(procs & 3, get), write: field((procs >> 2) & 3, set), name });
        at = name_at + 1 + found.last()?.name.len() as u64;
    }
    Some(found)
}
