/*
 * XRef — the PE layout of a .NET assembly: sections, data directories and the CLI header (#343)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A .NET assembly is a PE image, PE32 (an `AnyCPU` build, machine i386) or PE32+, whose data
//! directory 14 points at the CLI header. That header gives the runtime version it was built for,
//! the flags (IL only, 32-bit required or preferred), the entry point token, where the metadata is,
//! and, for a `ReadyToRun` image, the native header.

/// One section: its RVA, virtual size, file offset and raw size.
#[derive(Clone, Copy, Debug)]
pub struct Section {
    pub rva: u32,
    pub virtual_size: u32,
    pub offset: u32,
    pub raw_size: u32,
}

/// The parts of the PE headers a .NET assembly needs.
#[derive(Debug, Default)]
pub struct Layout {
    pub machine: u16,
    pub pe32_plus: bool,
    pub base: u64,
    pub sections: Vec<Section>,
    /// `(rva, size)` of each data directory.
    pub directories: Vec<(u32, u32)>,
}

/// The CLI header (`IMAGE_COR20_HEADER`).
#[derive(Debug, Default)]
pub struct CliHeader {
    pub runtime: (u16, u16),
    pub metadata: (u32, u32),
    pub flags: u32,
    pub entry_point: u32,
    pub resources: (u32, u32),
    pub managed_native: (u32, u32),
}

/// `COMIMAGE_FLAGS_ILONLY`, `_32BITREQUIRED`, `_STRONGNAMESIGNED`, `_NATIVE_ENTRYPOINT` and
/// `_32BITPREFERRED`, with the names `stats` prints.
pub const CLI_FLAGS: [(u32, &str); 6] = [
    (0x0001, "ILONLY"),
    (0x0002, "32BITREQUIRED"),
    (0x0004, "IL_LIBRARY"),
    (0x0008, "STRONGNAMESIGNED"),
    (0x0010, "NATIVE_ENTRYPOINT"),
    (0x0002_0000, "32BITPREFERRED"),
];

fn u16_at(data: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(data.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?))
}

impl Layout {
    /// The headers of the PE image `data`.
    pub fn parse(data: &[u8]) -> Option<Self> {
        let pe = u32_at(data, 0x3c)? as usize;
        if !data.starts_with(b"MZ") || data.get(pe..pe + 4)? != b"PE\0\0" {
            return None;
        }
        let machine = u16_at(data, pe + 4)?;
        let sections = usize::from(u16_at(data, pe + 6)?);
        let optional_size = usize::from(u16_at(data, pe + 20)?);
        let optional = pe + 24;
        let pe32_plus = match u16_at(data, optional)? {
            0x10b => false,
            0x20b => true,
            _ => return None,
        };
        let (base, directories_at) = if pe32_plus {
            (u64::from_le_bytes(data.get(optional + 24..optional + 32)?.try_into().ok()?), optional + 112)
        } else {
            (u64::from(u32_at(data, optional + 28)?), optional + 96)
        };
        let count = (u32_at(data, directories_at - 4)? as usize).min(16);
        let directories = (0..count)
            .map(|index| {
                Some((u32_at(data, directories_at + index * 8)?, u32_at(data, directories_at + index * 8 + 4)?))
            })
            .collect::<Option<Vec<_>>>()?;
        let table = optional + optional_size;
        let sections = (0..sections)
            .map(|index| {
                let at = table + index * 40;
                Some(Section {
                    virtual_size: u32_at(data, at + 8)?,
                    rva: u32_at(data, at + 12)?,
                    raw_size: u32_at(data, at + 16)?,
                    offset: u32_at(data, at + 20)?,
                })
            })
            .collect::<Option<Vec<_>>>()?;
        Some(Self { machine, pe32_plus, base, sections, directories })
    }

    /// The file offset of `rva`, inside a section's raw data.
    pub fn offset(&self, rva: u32) -> Option<usize> {
        self.sections.iter().find_map(|section| {
            let within = rva.checked_sub(section.rva)?;
            (within < section.raw_size).then(|| section.offset as usize + within as usize)
        })
    }

    /// The bytes of `(rva, size)`.
    pub fn bytes<'a>(&self, data: &'a [u8], (rva, size): (u32, u32)) -> Option<&'a [u8]> {
        let at = self.offset(rva)?;
        data.get(at..at.checked_add(size as usize)?)
    }

    /// The CLI header, when data directory 14 points at one.
    pub fn cli_header(&self, data: &[u8]) -> Option<CliHeader> {
        let &(rva, size) = self.directories.get(14)?;
        if rva == 0 || size < 0x48 {
            return None;
        }
        let at = self.offset(rva)?;
        let pair = |offset: usize| Some((u32_at(data, at + offset)?, u32_at(data, at + offset + 4)?));
        Some(CliHeader {
            runtime: (u16_at(data, at + 4)?, u16_at(data, at + 6)?),
            metadata: pair(8)?,
            flags: u32_at(data, at + 16)?,
            entry_point: u32_at(data, at + 20)?,
            resources: pair(24)?,
            managed_native: pair(64)?,
        })
    }
}

/// The GUID of the PDB a `CodeView` (`RSDS`) debug directory entry names: a portable PDB made for
/// the image has it as the start of its id.
pub fn pdb_guid(layout: &Layout, data: &[u8]) -> Option<[u8; 16]> {
    let &(rva, size) = layout.directories.get(6)?;
    let entries = layout.bytes(data, (rva, size))?;
    entries.as_chunks::<28>().0.iter().find_map(|entry| {
        let kind = u32::from_le_bytes(entry[12..16].try_into().ok()?);
        let raw = u32::from_le_bytes(entry[24..28].try_into().ok()?) as usize;
        let record = data.get(raw..raw + 20)?;
        (kind == 2 && record.starts_with(b"RSDS")).then(|| record[4..20].try_into().ok()).flatten()
    })
}

/// Whether `data` is a PE image with a CLI header: a .NET assembly.
pub fn is_managed(data: &[u8]) -> bool {
    Layout::parse(data).is_some_and(|layout| layout.cli_header(data).is_some())
}
