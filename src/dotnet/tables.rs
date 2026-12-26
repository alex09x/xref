/*
 * XRef — ECMA-335 metadata tables: the #~ stream's schema and row reading (#343)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! The `#~` stream holds every metadata table back to back. Its header gives the heap index sizes,
//! which tables are present and their row counts; a column is a fixed-width integer, a heap index
//! (2 or 4 bytes), a row index into one table (2 bytes unless that table has 65536 rows or more) or
//! a coded index into one of several tables (2 bytes unless one of them is too large for the bits
//! left beside the tag). Portable PDB tables (0x30..0x37) index the type-system tables of the
//! assembly, whose row counts the `#Pdb` stream gives.

// Metadata rows and indexes are at most 24 bits and IL offsets 32: the casts below keep them.
#![allow(clippy::cast_possible_truncation)]

/// The tables xref reads, by number.
pub const MODULE: usize = 0x00;
pub const TYPE_REF: usize = 0x01;
pub const TYPE_DEF: usize = 0x02;
pub const FIELD: usize = 0x04;
pub const METHOD_DEF: usize = 0x06;
pub const PARAM: usize = 0x08;
pub const INTERFACE_IMPL: usize = 0x09;
pub const MEMBER_REF: usize = 0x0a;
pub const STAND_ALONE_SIG: usize = 0x11;
pub const PROPERTY_MAP: usize = 0x15;
pub const PROPERTY: usize = 0x17;
pub const TYPE_SPEC: usize = 0x1b;
pub const METHOD_IMPL: usize = 0x19;
pub const MODULE_REF: usize = 0x1a;
pub const ASSEMBLY: usize = 0x20;
pub const ASSEMBLY_REF: usize = 0x23;
pub const MANIFEST_RESOURCE: usize = 0x28;
pub const NESTED_CLASS: usize = 0x29;
pub const GENERIC_PARAM: usize = 0x2a;
pub const METHOD_SPEC: usize = 0x2b;
pub const DOCUMENT: usize = 0x30;
pub const METHOD_DEBUG_INFORMATION: usize = 0x31;
pub const LOCAL_SCOPE: usize = 0x32;
pub const LOCAL_VARIABLE: usize = 0x33;

/// A column's kind.
#[derive(Clone, Copy)]
enum Col {
    U16,
    U32,
    Str,
    Guid,
    Blob,
    /// A row of one table.
    Row(usize),
    /// A coded index: its tag bits and the tables it can name (`NONE` for an unused tag).
    Coded(u32, &'static [usize]),
}

const NONE: usize = 0xff;
const TYPE_DEF_OR_REF: Col = Col::Coded(2, &[TYPE_DEF, TYPE_REF, TYPE_SPEC]);
const HAS_CONSTANT: Col = Col::Coded(2, &[FIELD, PARAM, PROPERTY]);
const HAS_CUSTOM_ATTRIBUTE: Col = Col::Coded(
    5,
    &[
        METHOD_DEF,
        FIELD,
        TYPE_REF,
        TYPE_DEF,
        PARAM,
        INTERFACE_IMPL,
        MEMBER_REF,
        MODULE,
        0x0e,
        PROPERTY,
        0x14,
        STAND_ALONE_SIG,
        MODULE_REF,
        TYPE_SPEC,
        ASSEMBLY,
        ASSEMBLY_REF,
        0x26,
        0x27,
        0x28,
        GENERIC_PARAM,
        0x2c,
        METHOD_SPEC,
    ],
);
const HAS_FIELD_MARSHAL: Col = Col::Coded(1, &[FIELD, PARAM]);
const HAS_DECL_SECURITY: Col = Col::Coded(2, &[TYPE_DEF, METHOD_DEF, ASSEMBLY]);
const MEMBER_REF_PARENT: Col = Col::Coded(3, &[TYPE_DEF, TYPE_REF, MODULE_REF, METHOD_DEF, TYPE_SPEC]);
const HAS_SEMANTICS: Col = Col::Coded(1, &[0x14, PROPERTY]);
const METHOD_DEF_OR_REF: Col = Col::Coded(1, &[METHOD_DEF, MEMBER_REF]);
const MEMBER_FORWARDED: Col = Col::Coded(1, &[FIELD, METHOD_DEF]);
const IMPLEMENTATION: Col = Col::Coded(2, &[0x26, ASSEMBLY_REF, 0x27]);
const CUSTOM_ATTRIBUTE_TYPE: Col = Col::Coded(3, &[NONE, NONE, METHOD_DEF, MEMBER_REF, NONE]);
const RESOLUTION_SCOPE: Col = Col::Coded(2, &[MODULE, MODULE_REF, ASSEMBLY_REF, TYPE_REF]);
const TYPE_OR_METHOD_DEF: Col = Col::Coded(1, &[TYPE_DEF, METHOD_DEF]);
const HAS_CUSTOM_DEBUG_INFORMATION: Col = Col::Coded(
    5,
    &[
        METHOD_DEF,
        FIELD,
        TYPE_REF,
        TYPE_DEF,
        PARAM,
        INTERFACE_IMPL,
        MEMBER_REF,
        MODULE,
        0x0e,
        PROPERTY,
        0x14,
        STAND_ALONE_SIG,
        MODULE_REF,
        TYPE_SPEC,
        ASSEMBLY,
        ASSEMBLY_REF,
        0x26,
        0x27,
        0x28,
        GENERIC_PARAM,
        0x2c,
        METHOD_SPEC,
        DOCUMENT,
        LOCAL_SCOPE,
        LOCAL_VARIABLE,
        0x34,
        0x35,
    ],
);

/// The columns of every table xref knows, by number; an empty schema for an unknown table.
const fn schema(table: usize) -> &'static [Col] {
    use Col::{Blob, Guid, Row, Str, U16, U32};
    match table {
        0x00 => &[U16, Str, Guid, Guid, Guid],
        0x01 => &[RESOLUTION_SCOPE, Str, Str],
        0x02 => &[U32, Str, Str, TYPE_DEF_OR_REF, Row(FIELD), Row(METHOD_DEF)],
        0x03 => &[Row(FIELD)],
        0x04 | 0x17 => &[U16, Str, Blob],
        0x05 => &[Row(METHOD_DEF)],
        0x06 => &[U32, U16, U16, Str, Blob, Row(PARAM)],
        0x07 => &[Row(PARAM)],
        0x08 | 0x33 => &[U16, U16, Str],
        0x09 => &[Row(TYPE_DEF), TYPE_DEF_OR_REF],
        0x0a => &[MEMBER_REF_PARENT, Str, Blob],
        0x0b => &[U16, HAS_CONSTANT, Blob],
        0x0c => &[HAS_CUSTOM_ATTRIBUTE, CUSTOM_ATTRIBUTE_TYPE, Blob],
        0x0d => &[HAS_FIELD_MARSHAL, Blob],
        0x0e => &[U16, HAS_DECL_SECURITY, Blob],
        0x0f => &[U16, U32, Row(TYPE_DEF)],
        0x10 | 0x1d => &[U32, Row(FIELD)],
        0x11 | 0x1b => &[Blob],
        0x12 => &[Row(TYPE_DEF), Row(0x14)],
        0x13 => &[Row(0x14)],
        0x14 => &[U16, Str, TYPE_DEF_OR_REF],
        0x15 => &[Row(TYPE_DEF), Row(PROPERTY)],
        0x16 => &[Row(PROPERTY)],
        0x18 => &[U16, Row(METHOD_DEF), HAS_SEMANTICS],
        0x19 => &[Row(TYPE_DEF), METHOD_DEF_OR_REF, METHOD_DEF_OR_REF],
        0x1a => &[Str],
        0x1c => &[U16, MEMBER_FORWARDED, Str, Row(MODULE_REF)],
        0x1e => &[U32, U32],
        0x1f | 0x21 => &[U32],
        0x20 => &[U32, U16, U16, U16, U16, U32, Blob, Str, Str],
        0x22 => &[U32, U32, U32],
        0x23 => &[U16, U16, U16, U16, U32, Blob, Str, Str, Blob],
        0x24 => &[U32, Row(ASSEMBLY_REF)],
        0x25 => &[U32, U32, U32, Row(ASSEMBLY_REF)],
        0x26 => &[U32, Str, Blob],
        0x27 => &[U32, U32, Str, Str, IMPLEMENTATION],
        0x28 => &[U32, U32, Str, IMPLEMENTATION],
        0x29 => &[Row(TYPE_DEF), Row(TYPE_DEF)],
        0x2a => &[U16, U16, TYPE_OR_METHOD_DEF, Str],
        0x2b => &[METHOD_DEF_OR_REF, Blob],
        0x2c => &[Row(GENERIC_PARAM), TYPE_DEF_OR_REF],
        0x30 => &[Blob, Guid, Blob, Guid],
        0x31 => &[Row(DOCUMENT), Blob],
        0x32 => &[Row(METHOD_DEF), Row(0x35), Row(LOCAL_VARIABLE), Row(0x34), U32, U32],
        0x34 => &[Str, Blob],
        0x35 => &[Row(0x35), Blob],
        0x36 => &[Row(METHOD_DEF), Row(METHOD_DEF)],
        0x37 => &[HAS_CUSTOM_DEBUG_INFORMATION, Guid, Blob],
        _ => &[],
    }
}

/// The tables of one `#~` stream: row counts, where each table starts and its column layout.
pub struct Tables {
    bytes: Vec<u8>,
    pub rows: [u32; 64],
    start: [usize; 64],
    row_size: [usize; 64],
    /// Each column's offset in a row and width, per table.
    columns: Vec<Vec<(usize, usize)>>,
}

impl Default for Tables {
    fn default() -> Self {
        Self { bytes: Vec::new(), rows: [0; 64], start: [0; 64], row_size: [0; 64], columns: Vec::new() }
    }
}

impl Tables {
    /// The tables of the `#~` (or `#-`) stream `stream`; `external` gives the row counts of
    /// tables another stream owns (a portable PDB's type-system tables), zero for none.
    pub fn parse(stream: &[u8], external: &[u32; 64]) -> Option<Self> {
        let heap_sizes = *stream.get(6)?;
        let valid = u64::from_le_bytes(stream.get(8..16)?.try_into().ok()?);
        let mut rows = [0_u32; 64];
        let mut at = 24;
        for (table, count) in rows.iter_mut().enumerate() {
            if valid & (1 << table) != 0 {
                *count = u32::from_le_bytes(stream.get(at..at + 4)?.try_into().ok()?);
                at += 4;
            }
        }
        // An uncompressed stream with extra data carries 4 more bytes.
        if heap_sizes & 0x40 != 0 {
            at += 4;
        }
        let counted = |table: usize| if rows[table] == 0 { external[table] } else { rows[table] };
        let width = |col: Col| -> usize {
            match col {
                Col::U16 => 2,
                Col::U32 => 4,
                Col::Str => 2 + 2 * usize::from(heap_sizes & 0x01 != 0),
                Col::Guid => 2 + 2 * usize::from(heap_sizes & 0x02 != 0),
                Col::Blob => 2 + 2 * usize::from(heap_sizes & 0x04 != 0),
                Col::Row(table) => 2 + 2 * usize::from(counted(table) >= 1 << 16),
                Col::Coded(bits, tables) => {
                    let largest =
                        tables.iter().filter(|&&table| table != NONE).map(|&table| counted(table)).max().unwrap_or(0);
                    2 + 2 * usize::from(largest >= 1 << (16 - bits))
                }
            }
        };
        let mut tables = Self { rows, columns: vec![Vec::new(); 64], ..Self::default() };
        for table in 0..64 {
            let mut offset = 0;
            for &col in schema(table) {
                let size = width(col);
                tables.columns[table].push((offset, size));
                offset += size;
            }
            if rows[table] != 0 && offset == 0 {
                // A table xref does not know: the ones after it cannot be found.
                return None;
            }
            tables.row_size[table] = offset;
            tables.start[table] = at;
            at = at.checked_add(offset.checked_mul(rows[table] as usize)?)?;
        }
        tables.bytes = stream.get(..at)?.to_vec();
        Some(tables)
    }

    /// Column `column` of row `row` (from 1) of `table`; 0 past the table.
    pub fn get(&self, table: usize, row: u32, column: usize) -> u32 {
        if row == 0 || row > self.rows[table] {
            return 0;
        }
        let Some(&(offset, size)) = self.columns[table].get(column) else { return 0 };
        let at = self.start[table] + (row as usize - 1) * self.row_size[table] + offset;
        match self.bytes.get(at..at + size) {
            Some([a, b]) => u32::from(u16::from_le_bytes([*a, *b])),
            Some([a, b, c, d]) => u32::from_le_bytes([*a, *b, *c, *d]),
            _ => 0,
        }
    }

    /// The token a coded index of `kind` names (table number in the top byte, row below).
    pub fn decode(table: usize, column: usize, value: u32) -> u32 {
        let Some(Col::Coded(bits, tables)) = schema(table).get(column).copied() else { return 0 };
        let tag = (value & ((1 << bits) - 1)) as usize;
        match tables.get(tag) {
            Some(&target) if target != NONE => ((target as u32) << 24) | (value >> bits),
            _ => 0,
        }
    }

    /// Column `column` of a row, as the token it codes.
    pub fn coded(&self, table: usize, row: u32, column: usize) -> u32 {
        Self::decode(table, column, self.get(table, row, column))
    }

    /// The rows of `list_table` that row `row` of `table` owns through its list column: from its
    /// value to the next row's (or the end of `list_table`).
    pub fn list(&self, table: usize, row: u32, column: usize, list_table: usize) -> std::ops::Range<u32> {
        let first = self.get(table, row, column).max(1);
        let end = if row < self.rows[table] { self.get(table, row + 1, column) } else { self.rows[list_table] + 1 };
        first..end.max(first).min(self.rows[list_table] + 1)
    }
}

/// The `TypeDefOrRefEncoded` index of a signature (II.23.2.8) as a token.
pub const fn type_def_or_ref(value: u32) -> u32 {
    let table = match value & 3 {
        0 => TYPE_DEF,
        1 => TYPE_REF,
        _ => TYPE_SPEC,
    };
    ((table as u32) << 24) | (value >> 2)
}

/// The table of a token.
pub const fn table_of(token: u32) -> usize {
    (token >> 24) as usize
}

/// The row of a token.
pub const fn row_of(token: u32) -> u32 {
    token & 0x00ff_ffff
}
