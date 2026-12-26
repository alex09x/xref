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

/// The name of a type, a Pascal short string at `va`: an identifier, followed by the arguments for an
/// instance of a generic type (`TList<System.LongInt>`, #474). The RTTI of such an instance has the
/// compiler's own name for it, `TList$1$MGSEE3C5F7E2B314D4C`.
pub fn type_string(image: &Image, va: u64) -> Option<String> {
    let len = *image.read(va, 1)?.first()?;
    let text = std::str::from_utf8(image.read(va + 1, usize::from(len))?).ok()?;
    let plain = |text: &str| {
        text.chars().next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
            && text.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$')
    };
    let arguments = |text: &str| {
        let mut depth = 0_i32;
        let inside = text.chars().all(|c| {
            depth += i32::from(c == '<') - i32::from(c == '>');
            depth > 0 && (c.is_ascii_alphanumeric() || "<>_.,$: []".contains(c))
        });
        inside && depth == 1
    };
    let named = match text.split_once('<') {
        Some((name, rest)) => plain(name) && rest.ends_with('>') && arguments(&text[name.len()..text.len() - 1]),
        None => plain(text),
    };
    named.then(|| text.to_owned())
}

/// Whether the RTTI of the class `name` may call it `internal`: by the same name, or for an instance
/// of a generic class by the compiler's own one (`TList$1$...` for `TList<...>`).
pub fn names_class(internal: &str, name: &str) -> bool {
    let generic = name.split_once('<').and_then(|(base, _)| internal.strip_prefix(base));
    internal == name || generic.is_some_and(|rest| rest.starts_with('$'))
}

/// The name of a unit at `va`, whose parts may be joined by dots (`Generics.Collections`).
fn unit_string(image: &Image, va: u64) -> Option<String> {
    let len = *image.read(va, 1)?.first()?;
    let text = std::str::from_utf8(image.read(va + 1, usize::from(len))?).ok()?;
    let part = |part: &str| {
        part.chars().next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
            && part.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    };
    text.split('.').all(part).then(|| text.to_owned())
}

/// The unit and own published properties of the class at `vmt`, from its RTTI at `type_info`.
pub fn class_data(image: &Image, vmt: u64, type_info: u64, name: &str) -> Option<(Option<String>, Vec<Property>)> {
    let base = type_info + 2 + name.len() as u64;
    // `ClassType` points back at the VMT, right after the name or after an attribute table.
    let data = [0, 8].into_iter().map(|skip| base + skip).find(|&at| image.read_u64(at) == Some(vmt))?;
    let unit_at = data + 18;
    let unit = unit_string(image, unit_at);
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
        // `ClassTab`: a count, then references to the variables holding each class's VMT. The compiler
        // counts them from 1 (#462).
        let class = u64::from(index)
            .checked_sub(1)
            .and_then(|index| image.read_u64(class_tab + 2 + index * 8))
            .and_then(|reference| image.read_u64(reference));
        at += 11 + name.len() as u64;
        fields.push(super::Field { name, offset, type_info: None, class });
    }
    // Not an extended table after all: keep the published fields only. It lists them again.
    for mut field in extended_fields(image, at, instance_size).unwrap_or_default() {
        let same = |other: &super::Field| other.offset == field.offset && other.name.eq_ignore_ascii_case(&field.name);
        if let Some(published) = fields.iter_mut().find(|other| same(other)) {
            field.class = published.class;
            *published = field;
        } else {
            fields.push(field);
        }
    }
    fields
}

/// An extended field table at `at`: a count, then fixed entries of offset, type reference, flags,
/// name pointer and attribute table; none unless every entry has a name and an offset below `limit`.
fn extended_fields(image: &Image, at: u64, limit: u64) -> Option<Vec<super::Field>> {
    let count = read_u16(image, at).filter(|&n| n > 0 && n <= MAX_FIELDS)?;
    (0..u64::from(count))
        .map(|index| {
            let entry = at + 2 + index * EXTENDED_FIELD;
            let offset = image.read_u64(entry).filter(|&offset| offset < limit)?;
            let name = short_string(image, image.read_u64(entry + 17)?)?;
            let type_info = image.read_u64(entry + 8).and_then(|reference| type_info(image, reference));
            Some(super::Field { name, offset, type_info, class: None })
        })
        .collect()
}

/// `tkRecord` in `TTypeKind`.
const TK_RECORD: u8 = 13;

/// A record type: its name, its size, and the fields its extended RTTI names (FPC 3.3), offsets
/// from the record's start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Record {
    pub name: String,
    /// The short RTTI with the managed fields only, which code passes to the runtime.
    pub init: u64,
    pub size: u64,
    pub fields: Vec<super::Field>,
}

/// The record whose RTTI is at `type_info`: kind and name, an attribute table (FPC 3.3), then
/// `RecInitInfo` (a `tkRecord` of the same name), `RecSize`, the count of managed fields and their
/// 16-byte entries, then with extended RTTI a field table like a class's. A record field of a
/// class holds the record itself, so an offset inside it reads one of its fields.
pub fn record(image: &Image, type_info: u64) -> Option<Record> {
    if image.read(type_info, 1)?.first() != Some(&TK_RECORD) {
        return None;
    }
    let name = type_string(image, type_info + 1)?;
    let same = |init: u64| {
        image.read(init, 1).is_some_and(|kind| kind[0] == TK_RECORD)
            && type_string(image, init + 1).is_some_and(|other| other == name)
    };
    let base = type_info + 2 + name.len() as u64;
    let at = [8, 0].into_iter().map(|skip| base + skip).find(|&at| image.read_u64(at).is_some_and(same))?;
    let init = image.read_u64(at)?;
    let size = u64::from(read_u32(image, at + 8)?);
    let managed = read_u32(image, at + 12)?;
    if size == 0 || size > super::MAX_INSTANCE || managed > u32::from(MAX_FIELDS) {
        return None;
    }
    let fields = extended_fields(image, at + 16 + u64::from(managed) * 16, size).unwrap_or_default();
    Some(Record { name, init, size, fields })
}

/// The RTTI of every record type in the data of `image`.
pub fn record_types(image: &Image) -> Vec<u64> {
    let mut found = Vec::new();
    for segment in image.metadata.load_segments.iter().filter(|segment| !segment.executable) {
        let start = segment.va.next_multiple_of(8);
        let bytes = usize::try_from(segment.file_size.saturating_sub(start - segment.va)).ok();
        let Some(bytes) = bytes.and_then(|len| image.read(start, len)) else { continue };
        for (index, chunk) in bytes.as_chunks::<8>().0.iter().enumerate() {
            // The kind, the length of the name and its first letter.
            if chunk[0] == TK_RECORD && chunk[1] != 0 && (chunk[2].is_ascii_alphabetic() || chunk[2] == b'_') {
                found.push(start + index as u64 * 8);
            }
        }
    }
    found
}

/// The name of the type whose RTTI is at `type_info`, of any kind.
pub fn type_name(image: &Image, type_info: u64) -> Option<String> {
    image.read(type_info, 1).filter(|kind| kind[0] <= 32)?;
    type_string(image, type_info + 1)
}

/// Bytes of a value of the type at `type_info`: a pointer for the types that are one, and the
/// sizes of the usual ordinal and real types.
pub fn width(image: &Image, type_info: u64) -> Option<u64> {
    // Strings, interfaces, classes, 64-bit integers, dynamic arrays, class references, pointers.
    const POINTERS: [u8; 11] = [8, 9, 10, 14, 15, 19, 20, 21, 24, 28, TK_POINTER];
    if POINTERS.contains(image.read(type_info, 1)?.first()?) {
        return Some(8);
    }
    let name = type_name(image, type_info)?.to_ascii_lowercase();
    Some(match name.as_str() {
        "boolean" | "bytebool" | "byte" | "shortint" | "ansichar" | "char" => 1,
        "word" | "smallint" | "widechar" | "wordbool" => 2,
        "integer" | "longint" | "cardinal" | "longword" | "dword" | "single" | "longbool" => 4,
        "double" | "tdatetime" | "currency" | "comp" => 8,
        _ => return None,
    })
}

/// The kinds whose RTTI code passes to the runtime (to initialize, copy or free a value): the
/// strings, variants, arrays, records, interfaces, classes, objects and dynamic arrays of Free
/// Pascal's `TTypeKind`, and of Delphi's, which numbers them differently.
const FPC_PASSED: [u8; 9] = [9, 11, 12, 13, 14, 15, 16, 21, 24];
const DELPHI_PASSED: [u8; 10] = [7, 10, 11, 12, 13, 14, 15, 17, 18, 22];

/// The name of the type whose RTTI is at `va` (`TBytes`), for the kinds code passes to the
/// runtime; a Free Pascal RTTI is 8-byte aligned (#342).
pub fn type_info_name(image: &Image, va: u64) -> Option<String> {
    let kind = *image.read(va, 1)?.first()?;
    let passed = if image.metadata.pascal == crate::image_format::Pascal::Delphi {
        DELPHI_PASSED.contains(&kind)
    } else {
        va.is_multiple_of(8) && FPC_PASSED.contains(&kind)
    };
    let name = type_string(image, va + 1).filter(|name| passed && name.len() >= 2)?;
    Some(name)
}

/// `tkPointer` in `TTypeKind`.
const TK_POINTER: u8 = 29;

/// The RTTI a typed pointer type (`POrder = ^TOrder`) at `type_info` points to: after its name, an
/// attribute table (FPC 3.3) and `RefType`, a reference to the target's RTTI.
pub fn pointer_target(image: &Image, type_info: u64) -> Option<u64> {
    if image.read(type_info, 1)?.first() != Some(&TK_POINTER) {
        return None;
    }
    let base = type_info + 2 + type_string(image, type_info + 1)?.len() as u64;
    [8, 0].into_iter().find_map(|skip| self::type_info(image, image.read_u64(base + skip)?))
}

fn read_u32(image: &Image, at: u64) -> Option<u32> {
    Some(u32::from_le_bytes(image.read(at, 4)?.try_into().ok()?))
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
    let is_rtti = |at: u64| image.read(at, 1).is_some_and(|kind| kind[0] <= 32) && type_string(image, at + 1).is_some();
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
