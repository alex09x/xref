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

/// Bytes of an extended field entry: offset, type reference, flags, name pointer, attribute table.
const EXTENDED_FIELD: u64 = 33;
/// The most entries a field table is believed to hold.
const MAX_FIELDS: u16 = 8192;

/// The fields a `vmtFieldTable` at `table` names: its published fields (`Count`, `ClassTab`, then
/// entries of offset, class index and name), then, from FPC 3.3 with extended RTTI, a count and
/// fixed entries for every field. An offset past the instance ends the extended part.
pub fn field_table(image: &Image, table: u64, instance_size: u64) -> Vec<super::Field> {
    let mut fields = Vec::new();
    let (Some(count), Some(class_tab)) = (read_u16(image, table), image.read_u64(table + 2)) else { return fields };
    if count > MAX_FIELDS {
        return fields;
    }
    let mut at = table + 10;
    for _ in 0..count {
        let (Some(offset), Some(index), Some(name)) =
            (image.read_u64(at), read_u16(image, at + 8), short_string(image, at + 10))
        else {
            return fields;
        };
        // `ClassTab`: a count, then references to the variables holding each class's VMT.
        let class =
            image.read_u64(class_tab + 2 + u64::from(index) * 8).and_then(|reference| image.read_u64(reference));
        at += 11 + name.len() as u64;
        fields.push(super::Field { name, offset, type_info: None, class });
    }
    let Some(extended) = read_u16(image, at).filter(|&n| n > 0 && n <= MAX_FIELDS) else { return fields };
    let mut found = Vec::with_capacity(usize::from(extended));
    for index in 0..u64::from(extended) {
        let entry = at + 2 + index * EXTENDED_FIELD;
        let name = image.read_u64(entry + 17).and_then(|name| short_string(image, name));
        let (Some(offset), Some(name)) = (image.read_u64(entry).filter(|&offset| offset < instance_size), name) else {
            // Not an extended table after all: keep the published fields only.
            return fields;
        };
        let type_info = image.read_u64(entry + 8).and_then(|reference| type_info(image, reference));
        found.push(super::Field { name, offset, type_info, class: None });
    }
    fields.extend(found);
    fields
}

/// The most published methods one method table is believed to hold.
const MAX_METHODS: u32 = 4096;

/// The published methods a `vmtMethodTable` at `table` names: a 32-bit count, then pairs of a name
/// pointer and code; none unless every entry reads.
pub fn method_table(image: &Image, table: u64, code: &[std::ops::Range<u64>]) -> Vec<(String, u64)> {
    let Some(count) = image.read(table, 4).and_then(|bytes| bytes.try_into().ok()).map(u32::from_le_bytes) else {
        return Vec::new();
    };
    if count > MAX_METHODS {
        return Vec::new();
    }
    // FPC 3.3 writes an empty table here and its extended one after it, with the names inline: not
    // read.
    let entry = |index: u64| {
        let at = table + 4 + index * 16;
        let name = short_string(image, image.read_u64(at)?)?;
        let address = image.read_u64(at + 8).filter(|address| code.iter().any(|range| range.contains(address)))?;
        Some((name, address))
    };
    (0..u64::from(count)).map(entry).collect::<Option<Vec<_>>>().unwrap_or_default()
}

/// The RTTI a type reference names: a `PPTypeInfo` (the variable holding it) or the RTTI itself.
fn type_info(image: &Image, reference: u64) -> Option<u64> {
    let is_rtti =
        |at: u64| image.read(at, 1).is_some_and(|kind| kind[0] <= 32) && short_string(image, at + 1).is_some();
    image.read_u64(reference).filter(|&at| is_rtti(at)).or_else(|| is_rtti(reference).then_some(reference))
}

fn read_u16(image: &Image, at: u64) -> Option<u16> {
    Some(u16::from_le_bytes(image.read(at, 2)?.try_into().ok()?))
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
        let type_info = image.read_u64(at).and_then(|reference| type_info(image, reference));
        found.push(Property { read: field(procs & 3, get), write: field((procs >> 2) & 3, set), type_info, name });
        at = name_at + 1 + found.last()?.name.len() as u64;
    }
    Some(found)
}
