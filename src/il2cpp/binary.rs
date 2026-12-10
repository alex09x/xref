/*
 * XRef — Unity IL2CPP: where the native code of each method is, field offsets and literal slots (#350)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! The game binary (`GameAssembly.dll`, `GameAssembly.dylib`, `libil2cpp.so`) holds one
//! `Il2CppCodeGenModule` per assembly: a pointer to the assembly's file name, the number of its
//! methods and a pointer to the array of their code, indexed by the row of each method's token. A
//! module is found by a pointer to its name. `Il2CppMetadataRegistration` holds, among its counts
//! and arrays, the number of type definitions twice (field offsets and type sizes), each followed
//! by a pointer: the field offsets are per type, an array of 32-bit offsets. Code reads a string
//! literal through a data slot that starts out holding an encoded literal index.

// Counts and indexes in these structures are 32-bit.
#![allow(clippy::cast_possible_truncation)]

use std::collections::HashMap;

use super::metadata::Metadata;
use crate::image::{Image, Slot};

/// `kIl2CppMetadataUsageStringLiteral`, in the top bits of an encoded usage.
const STRING_LITERAL_USAGE: u64 = 5;

/// The address a pointer slot holds: its relocation's target, else the bytes there.
pub fn pointer(image: &Image, place: u64) -> Option<u64> {
    match image.slot(place) {
        Some(Slot::Pointer(target)) => Some(target),
        Some(Slot::Import(_)) => None,
        None => image.read_u64(place).filter(|&value| value != 0),
    }
}

/// `(address, method index)` of every method whose code the binary holds, and where each
/// assembly's code-gen module is.
pub fn method_code(image: &Image, metadata: &Metadata) -> (Vec<(u64, usize)>, Vec<u64>) {
    let mut by_target: HashMap<u64, Vec<u64>> = HashMap::new();
    for &(place, target) in &image.pointers {
        by_target.entry(target).or_default().push(place);
    }
    let mut code = Vec::new();
    let mut modules = Vec::new();
    for assembly in &metadata.images {
        // The methods of the assembly, by the row of their token.
        let methods: Vec<(u32, usize)> = metadata.types[assembly.types.clone()]
            .iter()
            .flat_map(|ty| ty.methods.clone())
            .filter_map(|index| Some((metadata.methods.get(index)?.token & 0x00ff_ffff, index)))
            .collect();
        let Some(&largest) = methods.iter().map(|(row, _)| row).max() else { continue };
        let mut name = assembly.name.clone().into_bytes();
        name.push(0);
        let module = image.find(&name).into_iter().find_map(|text| {
            by_target.get(&text)?.iter().copied().find(|&module| {
                // The method count, then (8-byte aligned) the pointer to the code array.
                image.read_u32(module + 8).is_some_and(|count| count >= largest && count <= largest + 16)
            })
        });
        modules.extend(module);
        let Some(array) = module.and_then(|module| pointer(image, module + 16)) else { continue };
        for (row, index) in methods {
            if let Some(address) = pointer(image, array + 8 * u64::from(row.saturating_sub(1)))
                && image.function_at(address).is_some()
            {
                code.push((address, index));
            }
        }
    }
    code.sort_unstable();
    (code, modules)
}

/// The address of `Il2CppMetadataRegistration`: the place whose field-offset count and type-size
/// count (at +80 and +96) both equal the number of type definitions, each followed by a pointer.
pub fn registration(image: &Image, metadata: &Metadata) -> Option<u64> {
    let types = metadata.types.len() as u64;
    if types == 0 {
        return None;
    }
    let writable = image.metadata.load_segments.iter().filter(|segment| segment.writable && !segment.executable);
    for segment in writable {
        let end = segment.va + segment.file_size.min(segment.mem_size);
        let mut at = segment.va.next_multiple_of(8).max(segment.va + 80);
        while at + 32 <= end {
            if image.read_u64(at) == Some(types)
                && image.read_u64(at + 16) == Some(types)
                && pointer(image, at + 8).is_some()
                && pointer(image, at + 24).is_some()
            {
                return Some(at - 80);
            }
            at += 8;
        }
    }
    None
}

/// The field offsets of every type, from the registration at `base`: for type `t`, the offset of
/// each of its fields in order.
pub fn field_offsets(image: &Image, metadata: &Metadata, base: u64) -> Option<Vec<Vec<i32>>> {
    let offsets = pointer(image, base + 88)?;
    Some(
        metadata
            .types
            .iter()
            .enumerate()
            .map(|(index, ty)| {
                pointer(image, offsets + 8 * index as u64)
                    .map(|array| {
                        (0..ty.fields.len())
                            .map(|field| image.read_u32(array + 4 * field as u64).map_or(0, u32::cast_signed))
                            .collect()
                    })
                    .unwrap_or_default()
            })
            .collect(),
    )
}

/// What one `Il2CppType` of the binary is: its element type (`IL2CPP_TYPE_*`, as in ECMA-335),
/// its attributes (a field's: `static` is 0x10), and the type definition it names, if any.
#[derive(Clone, Copy, Debug, Default)]
pub struct TypeInfo {
    pub kind: u8,
    pub attrs: u16,
    pub definition: Option<usize>,
}

/// `IL2CPP_TYPE_VALUETYPE`, `_CLASS` and `_GENERICINST`.
pub const VALUETYPE: u8 = 0x11;
pub const CLASS: u8 = 0x12;
const GENERICINST: u8 = 0x15;

/// The `Il2CppType` at `at`.
pub fn type_at(image: &Image, metadata: &Metadata, at: u64) -> TypeInfo {
    let bits = image.read_u32(at + 8).unwrap_or(0);
    let kind = (bits >> 16) as u8;
    let definition = match kind {
        VALUETYPE | CLASS => image.read_u64(at),
        // A generic instance: its generic class names the definition (by index before version
        // 27, through the definition's type from then on).
        GENERICINST => pointer(image, at).and_then(|class| {
            if metadata.version < 27 {
                image.read_u64(class).map(|value| value & 0xffff_ffff)
            } else {
                pointer(image, class).and_then(|ty| image.read_u64(ty))
            }
        }),
        _ => None,
    }
    .and_then(|value| usize::try_from(value).ok())
    .filter(|&value| value < metadata.types.len());
    TypeInfo { kind, attrs: bits as u16, definition }
}

/// The binary's types, from the registration at `base`: `typesCount` at +48, the array at +56.
pub fn types(image: &Image, metadata: &Metadata, base: u64) -> Vec<TypeInfo> {
    let Some(count) = image.read_u64(base + 48).filter(|&count| count < 1 << 24) else { return Vec::new() };
    let Some(array) = pointer(image, base + 56) else { return Vec::new() };
    (0..count)
        .map(|index| {
            pointer(image, array + 8 * index).map_or_else(TypeInfo::default, |at| type_at(image, metadata, at))
        })
        .collect()
}

/// `(slot, literal index)` of the data slots holding an encoded string literal (version 27 and
/// later): `(5 << 29) | (index << 1) | 1`.
pub fn literal_slots(image: &Image, metadata: &Metadata) -> Vec<(u64, usize)> {
    if metadata.version < 27 {
        return Vec::new();
    }
    let count = metadata.literals.len();
    let mut slots = Vec::new();
    for segment in image.metadata.load_segments.iter().filter(|segment| segment.writable && !segment.executable) {
        let end = segment.va + segment.file_size.min(segment.mem_size);
        let mut at = segment.va.next_multiple_of(8);
        while at + 8 <= end {
            if let Some(value) = image.read_u64(at)
                && value & 1 == 1
                && value >> 29 == STRING_LITERAL_USAGE
                && image.slot(at).is_none()
            {
                let index = ((value & 0x1fff_ffff) >> 1) as usize;
                if index < count {
                    slots.push((at, index));
                }
            }
            at += 8;
        }
    }
    slots
}

#[cfg(test)]
mod tests {
    use super::super::metadata::{Field, Image as Assembly, Metadata, Method, Type};
    use super::{literal_slots, method_code, registration, types};
    use crate::image::{Image, Segment};
    use crate::image_format::LoadSegment;

    /// A data segment at 0x2000 holding a code-gen module for `A.dll`, its method array, a
    /// metadata registration, a literal slot and the name, with code at 0x1000.
    #[test]
    fn modules_registration_and_literal_slots() {
        let mut data = vec![0_u8; 0x1000];
        let mut put = |at: usize, value: u64| data[at..at + 8].copy_from_slice(&value.to_le_bytes());
        // The module at 0x2000: name, one method, its code array at 0x2040.
        put(0x0008, 1);
        // The registration at 0x2100: one type (twice), types at 0x2200, field offsets at 0x2300.
        put(0x0130, 1);
        put(0x0150, 1);
        put(0x0160, 1);
        // The type at 0x2400: a class (0x12) naming definition 0.
        put(0x0408, 0x12 << 16);
        // A literal slot holding literal 0: (5 << 29) | (0 << 1) | 1.
        put(0x0500, (5 << 29) | 1);
        data[0x0600..0x0606].copy_from_slice(b"A.dll\0");
        let pointers = vec![
            (0x2000, 0x2600),
            (0x2010, 0x2040),
            (0x2040, 0x1000),
            (0x2138, 0x2200),
            (0x2158, 0x2300),
            (0x2168, 0x2700),
            (0x2200, 0x2400),
        ];
        let mut image = Image {
            data,
            segments: vec![Segment { va: 0x2000, offset: 0, size: 0x1000 }],
            functions: std::iter::once(0x1000..0x1010).collect(),
            pointers,
            ..Image::default()
        };
        image.metadata.load_segments = vec![LoadSegment {
            va: 0x2000,
            file_offset: 0,
            file_size: 0x1000,
            mem_size: 0x1000,
            executable: false,
            writable: true,
        }];
        let metadata = Metadata {
            version: 29,
            images: vec![Assembly { name: "A.dll".to_owned(), types: 0..1 }],
            types: vec![Type { name: "Player".to_owned(), methods: 0..1, fields: 0..1, ..Type::default() }],
            methods: vec![Method { name: "Jump".to_owned(), token: 0x0600_0001, ..Method::default() }],
            fields: vec![Field { name: "speed".to_owned(), type_index: 0, token: 0x0400_0001 }],
            literals: vec!["hello".to_owned()],
        };
        assert_eq!(method_code(&image, &metadata), (vec![(0x1000, 0)], vec![0x2000]));
        let base = registration(&image, &metadata);
        assert_eq!(base, Some(0x2100));
        let kinds = types(&image, &metadata, 0x2100);
        assert_eq!((kinds[0].kind, kinds[0].definition), (0x12, Some(0)));
        assert_eq!(literal_slots(&image, &metadata), [(0x2500, 0)]);
    }
}
