/*
 * XRef — Delphi Win64 classes: virtual method slots and published properties (#372)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! The virtual methods of a Delphi class start at VMT offset 0 and run up to the first slot that
//! holds no code address, or to the data of the next class's VMT. The class's `tkClass` type
//! information ends with its own published properties: a count, then one `TPropInfo` each
//! (`PropType`, `GetProc`, `SetProc`, `StoredProc`, `Index`, `Default`, `NameIndex`, `Name`).

use super::Property;
use crate::image::Image;

/// The most virtual method slots read from one VMT.
const MAX_SLOTS: u64 = 4096;
/// The most properties one class is believed to publish.
const MAX_PROPERTIES: u16 = 4096;
/// `GetProc` or `SetProc` naming a field on Win64: the top byte is `0xff`, the rest the offset.
const FIELD_TAG: u64 = 0xff << 56;
/// The bytes of a `TPropInfo` before its name.
const PROP_INFO: u64 = 46;

/// The virtual methods of the class at `vmt`, slots before `limit` (the next class's data).
pub fn virtual_methods(image: &Image, vmt: u64, limit: u64) -> Vec<u64> {
    let code = &image.metadata.code_ranges;
    (0..MAX_SLOTS)
        .map(|slot| vmt + slot * 8)
        .take_while(|&at| at + 8 <= limit)
        .map_while(|at| image.read_u64(at).filter(|target| code.iter().any(|range| range.contains(target))))
        .collect()
}

/// The published properties the class's type information at `props` lists (`TPropData`).
pub fn properties(image: &Image, props: u64) -> Vec<Property> {
    let mut found = Vec::new();
    let Some(count) = super::delphi::read_u16(image, props).filter(|&n| n <= MAX_PROPERTIES) else { return found };
    let mut at = props + 2;
    for _ in 0..count {
        let (Some(prop_type), Some(get), Some(set), Some(name)) = (
            image.read_u64(at),
            image.read_u64(at + 8),
            image.read_u64(at + 16),
            super::rtti::short_string(image, at + PROP_INFO),
        ) else {
            return found;
        };
        let field = |proc: u64| (proc & FIELD_TAG == FIELD_TAG).then_some(proc & !FIELD_TAG);
        let type_info = (prop_type != 0).then(|| image.read_u64(prop_type)).flatten().filter(|&ti| ti != 0);
        at += PROP_INFO + 1 + name.len() as u64;
        found.push(Property { name, read: field(get), write: field(set), type_info });
    }
    found
}
