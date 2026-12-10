/*
 * XRef — Unity IL2CPP: the types, methods, fields and string literals of global-metadata.dat (#350)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! IL2CPP compiles a game's C# to native code and keeps what reflection needs in
//! `global-metadata.dat`: a header (`0xfab11baf`, a version, then the offset and size of each
//! table), an identifier heap, string literals, and tables of images (assemblies), type
//! definitions, methods and fields. Row layouts change between versions; xref reads 24.2 to 24.5
//! (Unity 2019), 27 and 29 (Unity 2020.2 to 2022) and 31 (Unity 2023 and 6).

// Table indexes and counts are 32-bit by format.
#![allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]

/// `0xfab11baf`.
const SANITY: u32 = 0xfab1_1baf;

/// Where each table's offset and size sit in the header, by table.
const STRING_LITERALS: usize = 0;
const STRING_LITERAL_DATA: usize = 1;
const STRINGS: usize = 2;
const METHODS: usize = 5;
const FIELDS: usize = 11;
const TYPE_DEFINITIONS: usize = 19;
const IMAGES: usize = 20;

/// The row layouts of one metadata version.
struct Layout {
    type_size: usize,
    /// Offsets in a type definition: declaring type, parent, flags, field start, method start,
    /// then the method and field counts (u16), the token and the by-value type.
    type_fields: [usize; 9],
    method_size: usize,
    /// Offsets in a method: declaring type, token, flags (u16), parameter count (u16).
    method_fields: [usize; 4],
    field_size: usize,
    field_token: usize,
    literal_size: usize,
}

const fn layout(version: i32) -> Option<Layout> {
    // name and namespace come first in every version.
    match version {
        24 => Some(Layout {
            type_size: 96,
            type_fields: [20, 24, 36, 40, 44, 72, 76, 92, 12],
            method_size: 36,
            method_fields: [4, 24, 28, 34],
            field_size: 16,
            field_token: 12,
            literal_size: 8,
        }),
        27 | 29 => Some(Layout {
            type_size: 88,
            type_fields: [12, 16, 28, 32, 36, 64, 68, 84, 8],
            method_size: 32,
            method_fields: [4, 20, 24, 30],
            field_size: 12,
            field_token: 8,
            literal_size: 8,
        }),
        31 => Some(Layout {
            type_size: 88,
            type_fields: [12, 16, 28, 32, 36, 64, 68, 84, 8],
            method_size: 36,
            method_fields: [4, 24, 28, 34],
            field_size: 12,
            field_token: 8,
            literal_size: 4,
        }),
        _ => None,
    }
}

/// A type definition.
#[derive(Clone, Debug, Default)]
pub struct Type {
    pub name: String,
    pub namespace: String,
    /// The enclosing type's index, for a nested type.
    pub declaring: Option<usize>,
    /// The type index (into the binary's types) of its parent and of the type itself.
    pub parent: i32,
    pub byval: i32,
    pub flags: u32,
    pub fields: std::ops::Range<usize>,
    pub methods: std::ops::Range<usize>,
    pub token: u32,
}

/// A method definition.
#[derive(Clone, Debug, Default)]
pub struct Method {
    pub name: String,
    pub declaring: usize,
    pub token: u32,
    pub flags: u16,
    pub parameters: u16,
}

/// A field definition.
#[derive(Clone, Debug, Default)]
pub struct Field {
    pub name: String,
    /// Its type, an index into the binary's types.
    pub type_index: i32,
    pub token: u32,
}

/// An image (one assembly) and its types.
#[derive(Clone, Debug, Default)]
pub struct Image {
    pub name: String,
    pub types: std::ops::Range<usize>,
}

/// What `global-metadata.dat` holds.
#[derive(Debug, Default)]
pub struct Metadata {
    pub version: i32,
    pub images: Vec<Image>,
    pub types: Vec<Type>,
    pub methods: Vec<Method>,
    pub fields: Vec<Field>,
    /// Each string literal's text.
    pub literals: Vec<String>,
}

fn u16_at(data: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(data.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?))
}

fn i32_at(data: &[u8], at: usize) -> Option<i32> {
    u32_at(data, at).map(u32::cast_signed)
}

/// A range of `count` rows from `start`, empty for the `-1` of no rows.
fn rows(start: i32, count: u16) -> std::ops::Range<usize> {
    if start < 0 {
        return 0..0;
    }
    start as usize..start as usize + usize::from(count)
}

impl Metadata {
    /// The metadata in `data`; an error says what does not read.
    pub fn parse(data: &[u8]) -> Result<Self, String> {
        if u32_at(data, 0) != Some(SANITY) {
            return Err("not IL2CPP metadata: no 0xfab11baf header".to_owned());
        }
        if data.len() < 8 + 8 * (IMAGES + 1) {
            return Err("a truncated IL2CPP metadata header".to_owned());
        }
        let version = i32_at(data, 4).unwrap_or(0);
        let layout = layout(version)
            .ok_or_else(|| format!("IL2CPP metadata version {version}: xref reads 24, 27, 29 and 31"))?;
        let table = |index: usize, row: usize| -> Result<&[u8], String> {
            let at = 8 + index * 8;
            let (offset, size) = (u32_at(data, at).unwrap_or(0) as usize, u32_at(data, at + 4).unwrap_or(0) as usize);
            let bytes = data.get(offset..offset.saturating_add(size)).ok_or("a table past the end of the metadata")?;
            if row > 1 && size % row != 0 {
                return Err(format!(
                    "IL2CPP metadata version {version}: a table whose size is no multiple of its rows"
                ));
            }
            Ok(bytes)
        };
        let strings = table(STRINGS, 1)?;
        let name = |index: u32| -> String {
            let Some(rest) = strings.get(index as usize..) else { return String::new() };
            let end = rest.iter().position(|&b| b == 0).unwrap_or(rest.len());
            String::from_utf8_lossy(&rest[..end]).into_owned()
        };
        let images = table(IMAGES, 40)?
            .as_chunks::<40>()
            .0
            .iter()
            .map(|row| Image {
                name: name(u32_at(row, 0).unwrap_or(0)),
                types: rows(
                    i32_at(row, 8).unwrap_or(-1),
                    u16::try_from(u32_at(row, 12).unwrap_or(0)).unwrap_or(u16::MAX),
                ),
            })
            .collect();
        let [declaring, parent, flags, field_start, method_start, method_count, field_count, token, byval] =
            layout.type_fields;
        let types = table(TYPE_DEFINITIONS, layout.type_size)?
            .chunks_exact(layout.type_size)
            .map(|row| Type {
                name: name(u32_at(row, 0).unwrap_or(0)),
                namespace: name(u32_at(row, 4).unwrap_or(0)),
                declaring: usize::try_from(i32_at(row, declaring).unwrap_or(-1)).ok(),
                parent: i32_at(row, parent).unwrap_or(-1),
                byval: i32_at(row, byval).unwrap_or(-1),
                flags: u32_at(row, flags).unwrap_or(0),
                fields: rows(i32_at(row, field_start).unwrap_or(-1), u16_at(row, field_count).unwrap_or(0)),
                methods: rows(i32_at(row, method_start).unwrap_or(-1), u16_at(row, method_count).unwrap_or(0)),
                token: u32_at(row, token).unwrap_or(0),
            })
            .collect();
        let [method_declaring, method_token, method_flags, parameters] = layout.method_fields;
        let methods = table(METHODS, layout.method_size)?
            .chunks_exact(layout.method_size)
            .map(|row| Method {
                name: name(u32_at(row, 0).unwrap_or(0)),
                declaring: i32_at(row, method_declaring).unwrap_or(0).max(0) as usize,
                token: u32_at(row, method_token).unwrap_or(0),
                flags: u16_at(row, method_flags).unwrap_or(0),
                parameters: u16_at(row, parameters).unwrap_or(0),
            })
            .collect();
        let fields = table(FIELDS, layout.field_size)?
            .chunks_exact(layout.field_size)
            .map(|row| Field {
                name: name(u32_at(row, 0).unwrap_or(0)),
                type_index: i32_at(row, 4).unwrap_or(-1),
                token: u32_at(row, layout.field_token).unwrap_or(0),
            })
            .collect();
        let literals = string_literals(
            table(STRING_LITERALS, layout.literal_size)?,
            table(STRING_LITERAL_DATA, 1)?,
            layout.literal_size,
        );
        Ok(Self { version, images, types, methods, fields, literals })
    }

    /// A type's full name: its namespace and the types it is nested in.
    pub fn type_name(&self, index: usize) -> String {
        let mut parts = Vec::new();
        let mut current = Some(index);
        // A damaged nesting chain ends after a few levels.
        for _ in 0..16 {
            let Some(ty) = current.and_then(|index| self.types.get(index)) else { break };
            parts.push(ty.name.clone());
            if ty.declaring.is_none() && !ty.namespace.is_empty() {
                parts.push(ty.namespace.clone());
            }
            current = ty.declaring;
        }
        parts.reverse();
        parts.join(".")
    }

    /// `Namespace.Type::Method` of method `index`.
    pub fn method_name(&self, index: usize) -> String {
        let method = &self.methods[index];
        format!("{}::{}", self.type_name(method.declaring), method.name)
    }
}

/// The text of each string literal: an index into the literal data and, before version 31, a
/// length (from 31 on, a literal runs to where the next begins).
fn string_literals(table: &[u8], data: &[u8], size: usize) -> Vec<String> {
    let starts: Vec<(usize, Option<usize>)> = table
        .chunks_exact(size)
        .map(|row| {
            if size == 8 {
                (u32_at(row, 4).unwrap_or(0) as usize, Some(u32_at(row, 0).unwrap_or(0) as usize))
            } else {
                (u32_at(row, 0).unwrap_or(0) as usize, None)
            }
        })
        .collect();
    starts
        .iter()
        .enumerate()
        .map(|(index, &(start, length))| {
            let end =
                length.map_or_else(|| starts.get(index + 1).map_or(data.len(), |next| next.0), |length| start + length);
            String::from_utf8_lossy(data.get(start..end).unwrap_or_default()).into_owned()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::Metadata;

    /// A version-29 file with one image, one type, one method, one field and one literal.
    #[test]
    fn a_version_29_file() {
        let mut data = vec![0_u8; 0x400];
        data[..4].copy_from_slice(&0xfab1_1baf_u32.to_le_bytes());
        data[4..8].copy_from_slice(&29_i32.to_le_bytes());
        let mut table = |index: usize, offset: u32, size: u32| {
            data[8 + index * 8..12 + index * 8].copy_from_slice(&offset.to_le_bytes());
            data[12 + index * 8..16 + index * 8].copy_from_slice(&size.to_le_bytes());
        };
        table(0, 0x100, 8);
        table(1, 0x108, 5);
        table(2, 0x110, 0x30);
        table(5, 0x140, 32);
        table(11, 0x160, 12);
        table(19, 0x170, 88);
        table(20, 0x1d0, 40);
        let mut put = |at: usize, bytes: &[u8]| data[at..at + bytes.len()].copy_from_slice(bytes);
        put(0x100, &[5, 0, 0, 0, 0, 0, 0, 0]);
        put(0x108, b"hello");
        put(0x110, b"\0Game\0Player\0Jump\0speed\0Assembly-CSharp.dll\0");
        // The method: name "Jump" (13), type 0, token 0x06000001, one parameter.
        put(0x140, &13_u32.to_le_bytes());
        put(0x154, &0x0600_0001_u32.to_le_bytes());
        put(0x15e, &1_u16.to_le_bytes());
        // The field: name "speed" (18).
        put(0x160, &18_u32.to_le_bytes());
        // The type: name "Player" (6), namespace "Game" (1), no declaring type, methods 0..1,
        // fields 0..1.
        put(0x170, &6_u32.to_le_bytes());
        put(0x174, &1_u32.to_le_bytes());
        put(0x17c, &(-1_i32).to_le_bytes());
        put(0x190, &0_i32.to_le_bytes());
        put(0x194, &0_i32.to_le_bytes());
        put(0x1b0, &1_u16.to_le_bytes());
        put(0x1b4, &1_u16.to_le_bytes());
        // The image: "Assembly-CSharp.dll" (24), types 0..1.
        put(0x1d0, &24_u32.to_le_bytes());
        put(0x1dc, &1_u32.to_le_bytes());
        let metadata = Metadata::parse(&data);
        assert!(metadata.is_ok(), "{:?}", metadata.err());
        let Ok(metadata) = metadata else { return };
        assert_eq!(metadata.images[0].name, "Assembly-CSharp.dll");
        assert_eq!(metadata.method_name(0), "Game.Player::Jump");
        assert_eq!(metadata.types[0].fields, 0..1);
        assert_eq!(metadata.fields[0].name, "speed");
        assert_eq!(metadata.literals, ["hello"]);
        assert!(Metadata::parse(&data[..8]).is_err());
    }
}
