/*
 * XRef — source lines of machine code from the DWARF line table
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! `.debug_line` maps each instruction of a unit to a file, line and column. A binary without
//! Rust panic locations gets its source places from here: `src`, `where`, `files`, `tree`, `func`.

use std::collections::HashMap;
use std::ops::Range;

use object::Object;

use crate::image::Image;
use crate::image_format::Kind;

/// Marks the end of a sequence: the address after its last instruction.
const END: u32 = u32::MAX;

#[derive(Clone, Copy)]
struct Row {
    address: u64,
    file: u32,
    line: u32,
    column: u32,
}

/// A source place: file, line and column (0 when the row has none).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place<'a> {
    pub file: &'a str,
    pub line: u32,
    pub column: u32,
}

impl std::fmt::Display for Place<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.column == 0 {
            write!(f, "{}:{}", self.file, self.line)
        } else {
            write!(f, "{}:{}:{}", self.file, self.line, self.column)
        }
    }
}

/// The line table commands read for source places: only for a binary without Rust panic
/// locations (`locations`), which name the source of Rust code themselves.
pub fn unless_panic_locations(
    image: &Image,
    locations: &[crate::locations::Location],
    within: Option<&Range<u64>>,
) -> Option<LineTable> {
    if locations.is_empty() { LineTable::read_within(image, within) } else { None }
}

/// The whole line table of `image`, read on the first call and kept with it.
pub fn cached(image: &Image) -> Option<&LineTable> {
    image.metadata.line_table.get_or_init(|| LineTable::read_within(image, None)).as_ref()
}

/// Every row of every line program, sorted by address.
pub struct LineTable {
    files: Vec<String>,
    rows: Vec<Row>,
}

impl LineTable {
    /// The line table of an ELF image, none without `.debug_line` rows: the rows of the units whose
    /// code overlaps `within` (all units without it), enough to place one function without reading
    /// every line program of a large binary.
    pub fn read_within(image: &Image, within: Option<&Range<u64>>) -> Option<Self> {
        if image.metadata.kind == Kind::MachO {
            return None;
        }
        let file = object::File::parse(image.data.as_slice()).ok()?;
        if object::ObjectSection::size(&file.section_by_name(".debug_line")?) == 0 {
            return None;
        }
        let sections = crate::debug_info::sections(&file, Some(&image.metadata.expanded_debug)).ok()?;
        let dwarf = crate::debug_info::dwarf(&sections);
        let mut table = Self { files: Vec::new(), rows: Vec::new() };
        let mut interned: HashMap<String, u32> = HashMap::new();
        let mut headers = dwarf.units();
        while let Ok(Some(header)) = headers.next() {
            let Ok(unit) = dwarf.unit(header) else { continue };
            if let Some(within) = within
                && !covers(&dwarf, &unit, within)
            {
                continue;
            }
            // A unit whose program is malformed keeps the rows read before the error.
            let _ = table.add_unit(&dwarf, &unit, &mut interned);
        }
        // An end row sorts before a row starting the next sequence at the same address.
        table.rows.sort_by_key(|row| (row.address, row.file != END));
        (!table.rows.is_empty()).then_some(table)
    }

    fn add_unit(
        &mut self,
        dwarf: &crate::debug_info::Dwarf<'_>,
        unit: &gimli::Unit<gimli::EndianSlice<'_, gimli::LittleEndian>>,
        interned: &mut HashMap<String, u32>,
    ) -> gimli::Result<()> {
        let Some(program) = unit.line_program.clone() else { return Ok(()) };
        let comp_dir = unit.comp_dir.map(|dir| dir.to_string_lossy().into_owned());
        let mut rows = program.rows();
        let mut files: HashMap<u64, u32> = HashMap::new();
        while let Some((header, row)) = rows.next_row()? {
            if row.end_sequence() {
                self.rows.push(Row { address: row.address(), file: END, line: 0, column: 0 });
                continue;
            }
            let Some(line) = row.line().and_then(|line| u32::try_from(line.get()).ok()) else { continue };
            let file = if let Some(&file) = files.get(&row.file_index()) {
                file
            } else {
                let Some(entry) = row.file(header) else { continue };
                let name = dwarf.attr_string(unit, entry.path_name())?.to_string_lossy().into_owned();
                let directory = entry
                    .directory(header)
                    .and_then(|dir| dwarf.attr_string(unit, dir).ok())
                    .map(|dir| dir.to_string_lossy().into_owned());
                let path = printable(path(&name, directory.as_deref(), comp_dir.as_deref()));
                let next = u32::try_from(self.files.len()).unwrap_or(END - 1);
                let file = *interned.entry(path).or_insert_with_key(|path| {
                    self.files.push(path.clone());
                    next
                });
                files.insert(row.file_index(), file);
                file
            };
            let column = match row.column() {
                gimli::ColumnType::LeftEdge => 0,
                gimli::ColumnType::Column(column) => u32::try_from(column.get()).unwrap_or(0),
            };
            self.rows.push(Row { address: row.address(), file, line, column });
        }
        Ok(())
    }

    fn place(&self, row: &Row) -> Option<Place<'_>> {
        let file = self.files.get(row.file as usize)?;
        Some(Place { file, line: row.line, column: row.column })
    }

    /// The source place of the instruction at `address`.
    pub fn at(&self, address: u64) -> Option<Place<'_>> {
        let end = self.rows.partition_point(|row| row.address <= address);
        self.rows[..end].last().and_then(|row| self.place(row))
    }

    /// The rows inside `range`, each place once where consecutive rows repeat it.
    pub fn within(&self, range: &Range<u64>) -> Vec<(u64, Place<'_>)> {
        let start = self.rows.partition_point(|row| row.address < range.start);
        let mut out: Vec<(u64, Place<'_>)> = Vec::new();
        for row in self.rows[start..].iter().take_while(|row| row.address < range.end) {
            let Some(place) = self.place(row) else { continue };
            if out.last().is_none_or(|(_, last)| *last != place) {
                out.push((row.address, place));
            }
        }
        out
    }

    /// Every row as `(address, place)`, in address order.
    pub fn rows(&self) -> impl Iterator<Item = (u64, Place<'_>)> + '_ {
        self.rows.iter().filter_map(|row| Some((row.address, self.place(row)?)))
    }
}

/// Whether the code of `unit` may overlap `within`: a unit that does not say where its code is
/// may.
fn covers(
    dwarf: &crate::debug_info::Dwarf<'_>,
    unit: &gimli::Unit<gimli::EndianSlice<'_, gimli::LittleEndian>>,
    within: &Range<u64>,
) -> bool {
    let Ok(mut ranges) = dwarf.unit_ranges(unit) else { return true };
    let mut any = false;
    while let Ok(Some(range)) = ranges.next() {
        any = true;
        if range.begin < within.end && within.start < range.end {
            return true;
        }
    }
    !any
}

/// A path from the input with control characters escaped, so each place stays on its line.
fn printable(path: String) -> String {
    if path.contains(char::is_control) { path.escape_debug().to_string() } else { path }
}

/// The path a row names: as given when absolute or in the unit's directory, else under its
/// directory, so a unit's own files stay short (`shapes.pas`, `lib/util.pas`).
fn path(name: &str, directory: Option<&str>, comp_dir: Option<&str>) -> String {
    let bytes = name.as_bytes();
    let absolute =
        name.starts_with(['/', '\\']) || (bytes.len() >= 3 && bytes[1] == b':' && matches!(bytes[2], b'/' | b'\\'));
    match directory {
        Some(directory) if !absolute && !directory.is_empty() && Some(directory) != comp_dir => {
            let separator = if directory.contains('\\') && !directory.contains('/') { '\\' } else { '/' };
            if directory.ends_with(['/', '\\']) {
                format!("{directory}{name}")
            } else {
                format!("{directory}{separator}{name}")
            }
        }
        _ => name.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::{END, LineTable, Place, Row, path, printable};

    #[test]
    fn rows_map_addresses_to_places_and_stop_at_sequence_ends() {
        let row = |address, file, line| Row { address, file, line, column: 0 };
        let table = LineTable {
            files: vec!["shapes.pas".to_owned(), "lib/util.pas".to_owned()],
            rows: vec![row(0x10, 0, 3), row(0x14, 0, 3), row(0x18, 0, 4), row(0x20, END, 0), row(0x30, 1, 9)],
        };
        let place = |file, line| Place { file, line, column: 0 };
        assert_eq!(table.at(0x16), Some(place("shapes.pas", 3)));
        assert_eq!(table.at(0x1f), Some(place("shapes.pas", 4)));
        assert_eq!(table.at(0x24), None);
        assert_eq!(table.at(0x8), None);
        assert_eq!(table.at(0x31).map(|p| p.to_string()).as_deref(), Some("lib/util.pas:9"));
        let rows = table.within(&(0x10..0x30));
        assert_eq!(rows, [(0x10, place("shapes.pas", 3)), (0x18, place("shapes.pas", 4))]);
        let column = Place { file: "a.c", line: 7, column: 5 };
        assert_eq!(column.to_string(), "a.c:7:5");
    }

    #[test]
    fn paths_stay_short_inside_the_unit_directory() {
        assert_eq!(path("shapes.pas", Some("/build"), Some("/build")), "shapes.pas");
        assert_eq!(path("stdio.h", Some("/usr/include"), Some("/build")), "/usr/include/stdio.h");
        assert_eq!(path("/abs/x.c", Some("/usr"), None), "/abs/x.c");
        assert_eq!(path("util.pas", Some("lib"), Some("/build")), "lib/util.pas");
        assert_eq!(path("file.c", Some(r"C:\src"), None), r"C:\src\file.c");
        assert_eq!(path(r"C:\src\file.c", Some("/build"), None), r"C:\src\file.c");
        assert_eq!(path("a.c", None, None), "a.c");
        assert_eq!(printable("bad\nname.c".to_owned()), "bad\\nname.c");
        assert_eq!(printable("lib/util.pas".to_owned()), "lib/util.pas");
    }
}
