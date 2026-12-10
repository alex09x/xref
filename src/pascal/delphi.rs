/*
 * XRef — Delphi Win64 classes: VMTs, field and method tables (#335, #336)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A Delphi (or C++Builder) Win64 VMT keeps its class data below the VMT pointer: a slot holding
//! the VMT's own address at -0xc8 (`vmtSelfPtr`), then `TypeInfo` at -0xa8, the field table at
//! -0xa0, the method table at -0x98, the class name at -0x88, the instance size at -0x80 and the
//! parent at -0x78. The field table names fields (legacy entries, then extended ones with a type
//! reference); the method table names methods (legacy entries, then extended ones pointing at
//! entries), so a Delphi image without symbols still names a large part of its code.

use std::collections::{BTreeMap, HashMap};

use super::{Class, Classes, Field};
use crate::image::Image;

pub(super) const SELF_PTR: u64 = 0xc8;
const TYPE_INFO: u64 = 0xa8;
const FIELD_TABLE: u64 = 0xa0;
const METHOD_TABLE: u64 = 0x98;
const CLASS_NAME: u64 = 0x88;
const INSTANCE_SIZE: u64 = 0x80;
const PARENT: u64 = 0x78;
/// `tkClass` in Delphi's `TTypeKind`.
const TK_CLASS: u8 = 7;
/// The largest instance size a VMT is believed to declare.
const MAX_INSTANCE: u64 = 1 << 24;
/// The most entries one field or method table is believed to hold.
const MAX_ENTRIES: u16 = 16_384;
/// The longest attribute data after an extended field entry.
const MAX_ATTRIBUTES: u64 = 1 << 12;

/// Every Delphi VMT of `image`: a slot holding its own address plus 0xc8 whose class name,
/// instance size and type information agree.
pub fn scan(image: &Image) -> Classes {
    let mut by_vmt = BTreeMap::new();
    for segment in &image.segments {
        let Some(bytes) = image.data.get(segment.offset..segment.offset + segment.size) else { continue };
        // Slots are 8-byte aligned in the address space.
        let skip = usize::try_from(segment.va.next_multiple_of(8) - segment.va).unwrap_or(0);
        for (index, chunk) in bytes.get(skip..).unwrap_or(&[]).as_chunks::<8>().0.iter().enumerate() {
            let at = segment.va + skip as u64 + 8 * index as u64;
            let value = u64::from_le_bytes(*chunk);
            if value == at.wrapping_add(SELF_PTR)
                && let Some(class) = vmt_at(image, value)
            {
                by_vmt.insert(class.vmt, class);
            }
        }
    }
    let parents: Vec<(u64, u64)> = by_vmt
        .keys()
        .filter_map(|&vmt| {
            // `vmtParent` points at the variable holding the parent's VMT.
            let reference = image.read_u64(vmt - PARENT).filter(|&r| r != 0)?;
            let parent = image.read_u64(reference)?;
            by_vmt.contains_key(&parent).then_some((vmt, parent))
        })
        .collect();
    for (vmt, parent) in parents {
        if let Some(class) = by_vmt.get_mut(&vmt) {
            class.parent = Some(parent);
        }
    }
    // Virtual slots run from offset 0 up to the data of the next class's VMT.
    let vmts: Vec<u64> = by_vmt.keys().copied().collect();
    for (index, vmt) in vmts.iter().enumerate() {
        let limit = vmts.get(index + 1).map_or(u64::MAX, |next| next.saturating_sub(SELF_PTR));
        if let Some(class) = by_vmt.get_mut(vmt) {
            class.methods = super::delphi_vmt::virtual_methods(image, *vmt, limit);
        }
    }
    let class_of: HashMap<u64, u64> =
        by_vmt.values().filter(|class| class.type_info != 0).map(|class| (class.type_info, class.vmt)).collect();
    for class in by_vmt.values_mut() {
        for field in &mut class.fields {
            field.class = field.class.or_else(|| class_of.get(&field.type_info?).copied());
        }
    }
    let by_name = by_vmt.iter().map(|(&vmt, class)| (class.name.clone(), vmt)).collect();
    Classes { all: by_vmt, by_name, by_type: class_of, records: HashMap::new(), pointers: HashMap::new() }
}

/// The class whose VMT is at `vmt`, when its name, size and type information agree.
fn vmt_at(image: &Image, vmt: u64) -> Option<Class> {
    let name = symbol_name(image, image.read_u64(vmt.checked_sub(CLASS_NAME)?)?)?;
    let size = u64::from(read_u32(image, vmt - INSTANCE_SIZE)?);
    if size == 0 || size > MAX_INSTANCE {
        return None;
    }
    let type_info = image.read_u64(vmt - TYPE_INFO)?;
    let (unit, properties) = if type_info == 0 {
        (None, Vec::new())
    } else {
        if image.read(type_info, 1)?.first() != Some(&TK_CLASS)
            || symbol_name(image, type_info + 1).as_deref() != Some(name.as_str())
        {
            return None;
        }
        // `TTypeData` of a class: ClassType, ParentInfo, PropCount, the unit's name, then the
        // class's own published properties.
        let unit_at = type_info + 2 + name.len() as u64 + 18;
        let unit = dotted_string(image, unit_at);
        let properties = unit
            .as_ref()
            .map(|unit| super::delphi_vmt::properties(image, unit_at + 1 + unit.len() as u64))
            .unwrap_or_default();
        (unit, properties)
    };
    let fields = image
        .read_u64(vmt - FIELD_TABLE)
        .filter(|&table| table != 0)
        .map(|table| field_table(image, table, size))
        .unwrap_or_default();
    let published = image
        .read_u64(vmt - METHOD_TABLE)
        .filter(|&table| table != 0)
        .map(|table| method_table(image, table))
        .unwrap_or_default();
    Some(Class {
        vmt,
        name,
        instance_size: size,
        parent: None,
        unit,
        type_info,
        properties,
        fields,
        methods: Vec::new(),
        published,
    })
}

/// A field table: `Count`, `ClassTab`, legacy entries (offset, class index, name), then `ExCount`
/// and extended entries (flags, type reference, offset, name, attribute data). An offset past the
/// instance or a name that does not read ends the extended part.
pub fn field_table(image: &Image, table: u64, instance_size: u64) -> Vec<Field> {
    let mut fields = Vec::new();
    let (Some(count), Some(class_tab)) = (read_u16(image, table), image.read_u64(table + 2)) else { return fields };
    if count > MAX_ENTRIES {
        return fields;
    }
    let mut at = table + 10;
    for _ in 0..count {
        let (Some(offset), Some(index), Some(name)) =
            (read_u32(image, at), read_u16(image, at + 4), super::rtti::short_string(image, at + 6))
        else {
            return fields;
        };
        // `ClassTab`: a count, then references to the variables holding each class's VMT.
        let class = (class_tab != 0)
            .then(|| image.read_u64(class_tab + 2 + u64::from(index) * 8).and_then(|r| image.read_u64(r)))
            .flatten();
        at += 7 + name.len() as u64;
        fields.push(Field { name, offset: u64::from(offset), type_info: None, class });
    }
    let Some(extended) = read_u16(image, at).filter(|&n| n <= MAX_ENTRIES) else { return fields };
    at += 2;
    let mut found = Vec::with_capacity(usize::from(extended));
    for _ in 0..extended {
        let reference = image.read_u64(at + 1);
        let (Some(offset), Some(name)) =
            (read_u32(image, at + 9).map(u64::from), super::rtti::short_string(image, at + 13))
        else {
            return fields;
        };
        let attributes = read_u16(image, at + 14 + name.len() as u64).map(u64::from);
        let Some(attributes) = attributes.filter(|&len| (2..=MAX_ATTRIBUTES).contains(&len)) else { return fields };
        if offset >= instance_size {
            return fields;
        }
        let type_info = reference.and_then(|reference| image.read_u64(reference)).filter(|&ti| ti != 0);
        at += 14 + name.len() as u64 + attributes;
        if !fields.iter().any(|field: &Field| field.offset == offset && field.name == name) {
            found.push(Field { name, offset, type_info, class: None });
        }
    }
    fields.extend(found);
    fields
}

/// A method table: `Count` legacy entries (`Len`, code, name), then `ExCount` extended entries
/// (a pointer to such an entry, flags, virtual index): `(name, code)` of each.
pub fn method_table(image: &Image, table: u64) -> Vec<(String, u64)> {
    let code = &image.metadata.code_ranges;
    let entry = |at: u64| {
        let name = symbol_name(image, at + 10)?;
        let address = image.read_u64(at + 2).filter(|address| code.iter().any(|range| range.contains(address)))?;
        Some((name, address))
    };
    let mut methods = Vec::new();
    let Some(count) = read_u16(image, table).filter(|&n| n <= MAX_ENTRIES) else { return methods };
    let mut at = table + 2;
    for _ in 0..count {
        let Some(len) = read_u16(image, at).filter(|&len| len >= 11) else { return methods };
        let Some(method) = entry(at) else { return methods };
        methods.push(method);
        at += u64::from(len);
    }
    let Some(extended) = read_u16(image, at).filter(|&n| n <= MAX_ENTRIES) else { return methods };
    for index in 0..u64::from(extended) {
        let Some(method) = image.read_u64(at + 2 + index * 12).and_then(entry) else { break };
        if !methods.contains(&method) {
            methods.push(method);
        }
    }
    methods
}

/// A short string naming a class or a method as Delphi writes them: a nested class
/// (`TList.TEnumerator`), a generic instance (`TList<System.Integer>`), a closure
/// (`TFoo.Run$ActRec`): printable ASCII without spaces, starting with a letter, `_` or `@`.
fn symbol_name(image: &Image, at: u64) -> Option<String> {
    let len = *image.read(at, 1)?.first()?;
    let text = std::str::from_utf8(image.read(at + 1, usize::from(len))?).ok()?;
    let first = text.chars().next()?;
    ((first.is_ascii_alphabetic() || first == '_' || first == '@')
        && text.bytes().all(|b| b.is_ascii_graphic() && b != b'"' && b != b'\''))
    .then(|| text.to_owned())
}

/// A short string of a unit name (`System.Classes`): letters, digits, `_` and `.`.
fn dotted_string(image: &Image, at: u64) -> Option<String> {
    let len = *image.read(at, 1)?.first()?;
    let text = std::str::from_utf8(image.read(at + 1, usize::from(len))?).ok()?;
    (len > 0 && text.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.')).then(|| text.to_owned())
}

pub(super) fn read_u16(image: &Image, at: u64) -> Option<u16> {
    Some(u16::from_le_bytes(image.read(at, 2)?.try_into().ok()?))
}

fn read_u32(image: &Image, at: u64) -> Option<u32> {
    Some(u32::from_le_bytes(image.read(at, 4)?.try_into().ok()?))
}

#[cfg(test)]
mod tests {
    use crate::image::{Image, Segment};

    /// One Delphi class laid out the way the Win64 compiler writes it: the VMT data below the VMT
    /// pointer, its RTTI with the unit, a field table with a legacy and an extended field, and a
    /// method table with a legacy and an extended method.
    #[test]
    fn a_delphi_vmt_names_its_class_fields_and_methods() {
        let base = 0x1000_u64;
        let mut data = vec![0_u8; 0x500];
        let put = |data: &mut Vec<u8>, at: u64, bytes: &[u8]| {
            let at = usize::try_from(at - base).unwrap_or_default();
            data[at..at + bytes.len()].copy_from_slice(bytes);
        };
        let vmt = 0x1100_u64;
        put(&mut data, vmt - 0xc8, &vmt.to_le_bytes());
        put(&mut data, vmt - 0xa8, &0x1200_u64.to_le_bytes());
        put(&mut data, vmt - 0xa0, &0x1280_u64.to_le_bytes());
        put(&mut data, vmt - 0x98, &0x1340_u64.to_le_bytes());
        put(&mut data, vmt - 0x88, &0x1300_u64.to_le_bytes());
        put(&mut data, vmt - 0x80, &0x40_u32.to_le_bytes());
        put(&mut data, 0x1300, b"\x0fTList<TThing>.T");
        // RTTI: tkClass, the name, ClassType, ParentInfo, PropCount, then the unit.
        put(&mut data, 0x1200, b"\x07\x0fTList<TThing>.T");
        put(&mut data, 0x1200 + 2 + 15 + 18, b"\x0bThings.Unit");
        // One published property, `Name`, read from the field at 8 and written by a method.
        put(&mut data, 0x122f, &1_u16.to_le_bytes());
        put(&mut data, 0x1231, &0x12f0_u64.to_le_bytes());
        put(&mut data, 0x1239, &(0xff00_0000_0000_0008_u64).to_le_bytes());
        put(&mut data, 0x1241, &0x1410_u64.to_le_bytes());
        put(&mut data, 0x125f, b"\x04Name");
        // Two virtual methods from VMT offset 0; the slot after them holds no code.
        put(&mut data, vmt, &0x1400_u64.to_le_bytes());
        put(&mut data, vmt + 8, &0x1410_u64.to_le_bytes());
        // Fields: one legacy (offset 8, `FName`), then one extended (`FOwner` at 0x10, typed as
        // the class itself through the variable at 0x12f0), with two bytes of attribute data.
        put(&mut data, 0x1280, &1_u16.to_le_bytes());
        put(&mut data, 0x128a, &8_u32.to_le_bytes());
        put(&mut data, 0x1290, b"\x05FName");
        put(&mut data, 0x1296, &1_u16.to_le_bytes());
        put(&mut data, 0x1299, &0x12f0_u64.to_le_bytes());
        put(&mut data, 0x12a1, &0x10_u32.to_le_bytes());
        put(&mut data, 0x12a5, b"\x06FOwner");
        put(&mut data, 0x12ac, &2_u16.to_le_bytes());
        put(&mut data, 0x12f0, &0x1200_u64.to_le_bytes());
        // Methods: one legacy entry (`Draw`), then one extended entry pointing at `Paint`.
        put(&mut data, 0x1340, &1_u16.to_le_bytes());
        put(&mut data, 0x1342, &15_u16.to_le_bytes());
        put(&mut data, 0x1344, &0x1400_u64.to_le_bytes());
        put(&mut data, 0x134c, b"\x04Draw");
        put(&mut data, 0x1351, &1_u16.to_le_bytes());
        put(&mut data, 0x1353, &0x1380_u64.to_le_bytes());
        put(&mut data, 0x1380, &16_u16.to_le_bytes());
        put(&mut data, 0x1382, &0x1410_u64.to_le_bytes());
        put(&mut data, 0x138a, b"\x05Paint");
        let mut image =
            Image { data, segments: vec![Segment { va: base, offset: 0, size: 0x500 }], ..Image::default() };
        image.metadata.code_ranges = std::iter::once(0x1400..0x1500).collect();
        let classes = super::scan(&image);
        let class = classes.at(vmt).unwrap_or_else(|| panic!("no class at {vmt:#x}"));
        assert_eq!((class.name.as_str(), class.instance_size), ("TList<TThing>.T", 0x40));
        assert_eq!(class.unit.as_deref(), Some("Things.Unit"));
        let fields: Vec<_> = class.fields.iter().map(|f| (f.name.as_str(), f.offset, f.class)).collect();
        assert_eq!(fields, [("FName", 8, None), ("FOwner", 0x10, Some(vmt))]);
        assert_eq!(class.published, [("Draw".to_owned(), 0x1400), ("Paint".to_owned(), 0x1410)]);
        assert_eq!(class.methods, [0x1400, 0x1410]);
        let props: Vec<_> = class.properties.iter().map(|p| (p.name.as_str(), p.read, p.write, p.type_info)).collect();
        assert_eq!(props, [("Name", Some(8), None, Some(0x1200))]);
    }
}
