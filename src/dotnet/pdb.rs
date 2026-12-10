/*
 * XRef — portable PDB: source lines and local names of a .NET assembly's methods (#343)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A portable PDB (`BSJB` at offset 0) is metadata of its own. `Document` rows name the source
//! files; a `MethodDebugInformation` row per method holds its sequence points (IL offset to line
//! and column, delta-encoded); `LocalScope` rows give each method's local variables by slot.

// Metadata rows and indexes are at most 24 bits and IL offsets 32: the casts below keep them.
#![allow(clippy::cast_possible_truncation)]

use std::path::Path;

use super::heaps::{compressed, compressed_signed};
use super::metadata::Metadata;
use super::tables::{DOCUMENT, LOCAL_SCOPE, LOCAL_VARIABLE, METHOD_DEBUG_INFORMATION, METHOD_DEF};

/// One sequence point: where IL offset `il_offset` comes from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SequencePoint {
    pub il_offset: u32,
    /// The document's index in `Pdb::documents`.
    pub document: usize,
    pub line: u32,
    pub column: u32,
    /// A point the debugger skips: compiler-generated code with no line.
    pub hidden: bool,
}

/// A portable PDB.
pub struct Pdb {
    pub md: Metadata,
    pub documents: Vec<String>,
}

impl Pdb {
    /// The portable PDB at `path`, if it is one and was made for an assembly with `methods`
    /// `MethodDef` rows whose `CodeView` entry names `guid`.
    pub fn load(path: &Path, methods: u32, guid: Option<[u8; 16]>) -> Option<Self> {
        let data = std::fs::read(path).ok()?;
        let md = Metadata::parse(&data)?;
        let stream = md.pdb.as_ref()?;
        if stream.type_system_rows[METHOD_DEF] != methods || guid.is_some_and(|guid| stream.id[..16] != guid) {
            return None;
        }
        let documents = (1..=md.tables.rows[DOCUMENT]).map(|row| document_name(&md, row)).collect();
        Some(Self { md, documents })
    }

    /// The sequence points of `MethodDef` row `method`.
    pub fn sequence_points(&self, method: u32) -> Vec<SequencePoint> {
        let t = &self.md.tables;
        if method == 0 || method > t.rows[METHOD_DEBUG_INFORMATION] {
            return Vec::new();
        }
        let document = t.get(METHOD_DEBUG_INFORMATION, method, 0);
        let blob = self.md.heaps.blob(t.get(METHOD_DEBUG_INFORMATION, method, 1));
        decode_points(blob, document).unwrap_or_default()
    }

    /// The source line of IL offset `offset` in `MethodDef` row `method`: the last visible point
    /// at or before it.
    pub fn line_at(&self, method: u32, offset: u32) -> Option<(&str, u32)> {
        let points = self.sequence_points(method);
        let point = points.iter().rfind(|point| !point.hidden && point.il_offset <= offset)?;
        Some((self.documents.get(point.document)?.as_str(), point.line))
    }

    /// The first visible source line of `MethodDef` row `method`.
    pub fn first_line(&self, method: u32) -> Option<(&str, u32)> {
        let points = self.sequence_points(method);
        let point = points.iter().find(|point| !point.hidden)?;
        Some((self.documents.get(point.document)?.as_str(), point.line))
    }

    /// The local variables of `MethodDef` row `method`: `(slot, name)`.
    pub fn locals(&self, method: u32) -> Vec<(u16, String)> {
        let t = &self.md.tables;
        let mut locals = Vec::new();
        for scope in 1..=t.rows[LOCAL_SCOPE] {
            if t.get(LOCAL_SCOPE, scope, 0) != method {
                continue;
            }
            for variable in t.list(LOCAL_SCOPE, scope, 2, LOCAL_VARIABLE) {
                let slot = t.get(LOCAL_VARIABLE, variable, 1) as u16;
                let name = self.md.heaps.string(t.get(LOCAL_VARIABLE, variable, 2)).to_owned();
                if !locals.iter().any(|(known, _)| *known == slot) {
                    locals.push((slot, name));
                }
            }
        }
        locals
    }
}

/// A document's name: a separator, then blob parts joined by it.
fn document_name(md: &Metadata, row: u32) -> String {
    let blob = md.heaps.blob(md.tables.get(DOCUMENT, row, 0));
    let Some((&separator, mut rest)) = blob.split_first() else { return String::new() };
    let mut parts = Vec::new();
    while let Some((part, len)) = compressed(rest) {
        parts.push(String::from_utf8_lossy(md.heaps.blob(part)).into_owned());
        rest = &rest[len..];
    }
    let separator = if separator == 0 { String::new() } else { char::from(separator).to_string() };
    parts.join(&separator)
}

/// The sequence points of a blob; `document` is the method's document row, 0 when the blob
/// names it.
fn decode_points(blob: &[u8], document: u32) -> Option<Vec<SequencePoint>> {
    let unsigned = |at: &mut usize| -> Option<u32> {
        let (value, len) = compressed(blob.get(*at..)?)?;
        *at += len;
        Some(value)
    };
    let signed = |at: &mut usize| -> Option<i32> {
        let (value, len) = compressed_signed(blob.get(*at..)?)?;
        *at += len;
        Some(value)
    };
    let mut at = 0;
    let _locals_signature = unsigned(&mut at)?;
    let mut document = if document == 0 { unsigned(&mut at)? } else { document };
    let mut points = Vec::new();
    let (mut offset, mut line, mut column) = (0_u32, 0_i64, 0_i64);
    let mut seen_visible = false;
    while at < blob.len() {
        let delta = unsigned(&mut at)?;
        if delta == 0 && !points.is_empty() {
            document = unsigned(&mut at)?;
            continue;
        }
        offset += delta;
        let delta_lines = unsigned(&mut at)?;
        let delta_columns = if delta_lines == 0 { i64::from(unsigned(&mut at)?) } else { i64::from(signed(&mut at)?) };
        if delta_lines == 0 && delta_columns == 0 {
            points.push(SequencePoint {
                il_offset: offset,
                document: (document as usize).saturating_sub(1),
                line: 0,
                column: 0,
                hidden: true,
            });
            continue;
        }
        if seen_visible {
            line += i64::from(signed(&mut at)?);
            column += i64::from(signed(&mut at)?);
        } else {
            line = i64::from(unsigned(&mut at)?);
            column = i64::from(unsigned(&mut at)?);
            seen_visible = true;
        }
        points.push(SequencePoint {
            il_offset: offset,
            document: (document as usize).saturating_sub(1),
            line: u32::try_from(line).ok()?,
            column: u32::try_from(column).ok()?,
            hidden: false,
        });
    }
    Some(points)
}

#[cfg(test)]
mod tests {
    use super::decode_points;

    #[test]
    fn sequence_points_are_delta_encoded() {
        // locals 0; offset 0 lines +0 columns +5 at line 10 column 9; offset +3 hidden;
        // offset +2 lines +0 columns +4 at line +2 column -2.
        let blob = [0, 0, 0, 5, 10, 9, 3, 0, 0, 2, 0, 4, 4, 0x7d];
        let points = decode_points(&blob, 1).unwrap_or_default();
        let summary: Vec<_> = points.iter().map(|p| (p.il_offset, p.line, p.column, p.hidden)).collect();
        assert_eq!(summary, [(0, 10, 9, false), (3, 0, 0, true), (5, 12, 7, false)]);
    }
}

#[cfg(test)]
mod fixture_tests {
    use super::Pdb;

    /// The fixture's PDB: `Describe` (`MethodDef` row 14) starts with a hidden point (the `switch`),
    /// then its first case is line 86.
    #[test]
    fn the_fixture_pdb_gives_lines_and_locals() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/dotnet/Shapes.pdb");
        let pdb = Pdb::load(&path, 26, None);
        assert!(pdb.is_some(), "the PDB reads");
        let Some(pdb) = pdb else { return };
        let points = pdb.sequence_points(14);
        assert!(!points.is_empty(), "{points:?}");
        assert_eq!(pdb.line_at(14, 0), None, "{points:?}");
        assert_eq!(pdb.line_at(14, 9), Some(("/src/Shapes.cs", 86)), "{points:?} {:?}", pdb.documents);
        assert_eq!(pdb.first_line(14), Some(("/src/Shapes.cs", 86)));
        assert_eq!(pdb.locals(14), [(0, "shape".to_owned())]);
    }
}
