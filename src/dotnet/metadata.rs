/*
 * XRef — the ECMA-335 metadata root: its version string and streams (#343)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! The metadata root starts with `BSJB`, a version string (`v4.0.30319`) and a list of streams,
//! each an offset, a size and a name: `#~` (or `#-`) for the tables and the four heaps. A portable
//! PDB is a metadata root of its own with a `#Pdb` stream, which gives the row counts of the
//! assembly tables its own tables index.

use super::heaps::Heaps;
use super::tables::Tables;

/// The `#Pdb` stream of a portable PDB.
#[derive(Debug)]
pub struct PdbStream {
    pub id: [u8; 20],
    pub type_system_rows: [u32; 64],
}

/// A metadata root: its version, heaps and tables.
#[derive(Default)]
pub struct Metadata {
    pub version: String,
    pub heaps: Heaps,
    pub tables: Tables,
    pub pdb: Option<PdbStream>,
}

fn u32_at(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?))
}

impl Metadata {
    /// The metadata root at the start of `root`.
    pub fn parse(root: &[u8]) -> Option<Self> {
        if !root.starts_with(b"BSJB") {
            return None;
        }
        let length = u32_at(root, 12)? as usize;
        let version = root.get(16..16 + length)?;
        let version = String::from_utf8_lossy(&version[..version.iter().position(|&b| b == 0).unwrap_or(length)]);
        let mut at = 16 + length.next_multiple_of(4) + 2;
        let count = u16::from_le_bytes(root.get(at..at + 2)?.try_into().ok()?);
        at += 2;
        let mut streams = Vec::new();
        for _ in 0..count {
            let (offset, size) = (u32_at(root, at)? as usize, u32_at(root, at + 4)? as usize);
            let name = root.get(at + 8..at + 8 + 32)?;
            let name_len = name.iter().position(|&b| b == 0)?;
            streams.push((String::from_utf8_lossy(&name[..name_len]).into_owned(), offset, size));
            at += 8 + (name_len + 1).next_multiple_of(4);
        }
        let stream = |wanted: &str| {
            streams
                .iter()
                .find(|(name, ..)| name == wanted)
                .and_then(|&(_, offset, size)| root.get(offset..offset.checked_add(size)?))
        };
        let pdb = stream("#Pdb").and_then(pdb_stream);
        let external = pdb.as_ref().map_or([0; 64], |pdb| pdb.type_system_rows);
        let tables = Tables::parse(stream("#~").or_else(|| stream("#-"))?, &external)?;
        let heaps = Heaps {
            strings: stream("#Strings").unwrap_or_default().to_vec(),
            user_strings: stream("#US").unwrap_or_default().to_vec(),
            blobs: stream("#Blob").unwrap_or_default().to_vec(),
            guids: stream("#GUID").unwrap_or_default().to_vec(),
        };
        Some(Self { version: version.into_owned(), heaps, tables, pdb })
    }
}

/// The `#Pdb` stream: the PDB id and the row counts of the assembly's tables.
fn pdb_stream(bytes: &[u8]) -> Option<PdbStream> {
    let id = bytes.get(..20)?.try_into().ok()?;
    let referenced = u64::from_le_bytes(bytes.get(24..32)?.try_into().ok()?);
    let mut rows = [0_u32; 64];
    let mut at = 32;
    for (table, count) in rows.iter_mut().enumerate() {
        if referenced & (1 << table) != 0 {
            *count = u32_at(bytes, at)?;
            at += 4;
        }
    }
    Some(PdbStream { id, type_system_rows: rows })
}
