/*
 * XRef — function names and ranges from the DWARF of an ELF without `.symtab`
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A binary can keep its DWARF and lose `.symtab` (Free Pascal builds often do): every
//! `DW_TAG_subprogram` with code still names a function and bounds it. The name is `DW_AT_name`
//! qualified by the classes, structures and namespaces around it (`TShape.Area` in Pascal,
//! `ns::f` elsewhere), the name of the declaration it completes, or its linkage name.

use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap};
use std::ops::Range;

use gimli::{AttributeValue, DebuggingInformationEntry, EndianSlice, LittleEndian, Unit, UnitOffset};
use object::{Object, ObjectSection};
use rayon::prelude::*;

pub type Dwarf<'a> = gimli::Dwarf<EndianSlice<'a, LittleEndian>>;
type Reader<'a> = EndianSlice<'a, LittleEndian>;

/// A function the DWARF names: its code, its name and its unit's language.
pub struct Subprogram {
    pub range: Range<u64>,
    pub name: String,
    pub language: &'static str,
}

/// What the DWARF of a binary says about its functions, for `stats` and `query info`.
#[derive(Clone, Debug, Default)]
pub struct Summary {
    pub units: usize,
    /// Named functions with code.
    pub functions: usize,
    /// Source languages by how many named functions each has, most first.
    pub languages: Vec<(&'static str, usize)>,
    /// The `DW_AT_producer` of the unit with the most functions.
    pub producer: Option<String>,
    /// Units that did not parse; their functions have no names.
    pub skipped_units: usize,
}

impl Summary {
    /// The language most functions are written in.
    pub fn language(&self) -> Option<&'static str> {
        self.languages.first().map(|(language, _)| *language)
    }
}

/// The largest section a compressed debug section may expand to.
const MAX_UNCOMPRESSED: u64 = 1 << 30;
/// How many times its compressed size a debug section may expand to.
const MAX_RATIO: u64 = 256;

/// The sections names and line tables read: not `.debug_aranges` or the location lists, which
/// a compressed binary would expand for nothing.
const READ: [gimli::SectionId; 10] = [
    gimli::SectionId::DebugAbbrev,
    gimli::SectionId::DebugAddr,
    gimli::SectionId::DebugInfo,
    gimli::SectionId::DebugLine,
    gimli::SectionId::DebugLineStr,
    gimli::SectionId::DebugStr,
    gimli::SectionId::DebugStrOffsets,
    gimli::SectionId::DebugTypes,
    gimli::SectionId::DebugRanges,
    gimli::SectionId::DebugRngLists,
];

/// The compressed debug sections of an image, expanded once when it was loaded: later reads of its
/// line table borrow them.
#[derive(Default)]
pub struct Expanded(HashMap<gimli::SectionId, Vec<u8>>);

/// The bytes of the DWARF sections of an image, by section.
pub type Sections<'a> = HashMap<gimli::SectionId, Cow<'a, [u8]>>;

/// The DWARF sections of `file`: borrowed from the file or from `expanded`, else expanded now, in
/// parallel. An absent or unread section is missing.
pub fn sections<'a>(file: &object::File<'a>, expanded: Option<&'a Expanded>) -> Result<Sections<'a>, String> {
    let found: Vec<(gimli::SectionId, object::Section<'a, '_>)> =
        READ.iter().filter_map(|id| Some((*id, file.section_by_name(id.name())?))).collect();
    found
        .par_iter()
        .map(|(id, section)| {
            expanded.and_then(|kept| kept.0.get(id)).map_or_else(
                || uncompressed(section).map(|bytes| (*id, bytes)),
                |bytes| Ok((*id, Cow::Borrowed(bytes.as_slice()))),
            )
        })
        .collect()
}

/// gimli's reader over `sections`.
pub fn dwarf<'b>(sections: &'b Sections<'_>) -> Dwarf<'b> {
    let loaded = gimli::DwarfSections::load(|id| -> Result<&'b [u8], std::convert::Infallible> {
        Ok(sections.get(&id).map_or(&[][..], AsRef::as_ref))
    });
    let loaded = match loaded {
        Ok(loaded) => loaded,
        Err(never) => match never {},
    };
    loaded.borrow(|section| EndianSlice::new(section, LittleEndian))
}

/// The sections `sections` had to expand, to keep with the image.
fn keep(sections: Sections<'_>) -> Expanded {
    Expanded(
        sections
            .into_iter()
            .filter_map(|(id, bytes)| match bytes {
                Cow::Owned(bytes) => Some((id, bytes)),
                Cow::Borrowed(_) => None,
            })
            .collect(),
    )
}

/// The bytes of a section, expanded when `SHF_COMPRESSED` (zlib or zstd, as `ld
/// --compress-debug-sections` writes them).
fn uncompressed<'a>(section: &object::Section<'a, '_>) -> Result<Cow<'a, [u8]>, String> {
    use object::CompressionFormat;
    let compressed = section.compressed_data().map_err(|e| e.to_string())?;
    let size = compressed.uncompressed_size;
    if compressed.format == CompressionFormat::None {
        return Ok(Cow::Borrowed(compressed.data));
    }
    // The header's size comes from the input: debug information compresses some 3 to 10 times, so
    // a section claiming far more than its compressed bytes can hold is refused before allocating.
    let most = (compressed.data.len() as u64).saturating_mul(MAX_RATIO).clamp(1 << 16, MAX_UNCOMPRESSED);
    if size > most {
        return Err(format!("a compressed debug section of {} bytes claims {size}", compressed.data.len()));
    }
    let size = usize::try_from(size).map_err(|e| e.to_string())?;
    match compressed.format {
        CompressionFormat::Zlib => miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(compressed.data, size)
            .map(Cow::Owned)
            .map_err(|e| format!("zlib debug section: {e:?}")),
        CompressionFormat::Zstandard => {
            let mut out = vec![0_u8; size];
            let written = zstd_safe::decompress(out.as_mut_slice(), compressed.data)
                .map_err(|code| format!("zstd debug section: {}", zstd_safe::get_error_name(code)))?;
            out.truncate(written);
            Ok(Cow::Owned(out))
        }
        _ => Err("a debug section is compressed in an unknown format".to_owned()),
    }
}

/// The functions `file`'s DWARF names, sorted by start, with a summary and the sections it
/// expanded; none without `.debug_info`.
pub fn subprograms(file: &object::File<'_>) -> Result<Option<(Vec<Subprogram>, Summary, Expanded)>, String> {
    if file.section_by_name(".debug_info").is_none() {
        return Ok(None);
    }
    let sections = sections(file, None)?;
    let (found, summary) = named(&dwarf(&sections))?;
    Ok(Some((found, summary, keep(sections))))
}

/// The named functions of every unit, read in parallel. A unit that does not parse is skipped and
/// counted: the others keep their names.
fn named(dwarf: &Dwarf<'_>) -> Result<(Vec<Subprogram>, Summary), String> {
    let mut headers = Vec::new();
    let mut iter = dwarf.units();
    let mut skipped = 0;
    loop {
        match iter.next() {
            Ok(Some(header)) => headers.push(header),
            Ok(None) => break,
            // The rest of `.debug_info` cannot be walked past a header that does not parse.
            Err(_) => {
                skipped += 1;
                break;
            }
        }
    }
    let read: Vec<gimli::Result<_>> = headers
        .into_par_iter()
        .map(|header| {
            let unit = dwarf.unit(header)?;
            let (language, producer) = unit_identity(dwarf, &unit);
            let mut found = Vec::new();
            unit_subprograms(dwarf, &unit, language, &mut found)?;
            Ok((found, producer))
        })
        .collect();
    let total = read.len();
    let units: Vec<_> = read.into_iter().filter_map(Result::ok).collect();
    skipped += total - units.len();
    if units.is_empty() && skipped > 0 {
        return Err("no unit of .debug_info parses".to_owned());
    }
    let mut summary = Summary { units: units.len(), ..Summary::default() };
    summary.skipped_units = skipped;
    let mut producer: Option<(usize, String)> = None;
    let mut found = Vec::new();
    for (functions, text) in units {
        if let Some(text) = text
            && !functions.is_empty()
            && producer.as_ref().is_none_or(|(most, _)| functions.len() > *most)
        {
            producer = Some((functions.len(), text));
        }
        found.extend(functions);
    }
    found.sort_by(|a, b| (a.range.start, a.range.end, &a.name).cmp(&(b.range.start, b.range.end, &b.name)));
    found.dedup_by(|a, b| a.range == b.range && a.name == b.name);
    let mut languages: BTreeMap<&'static str, usize> = BTreeMap::new();
    for subprogram in &found {
        *languages.entry(subprogram.language).or_default() += 1;
    }
    summary.functions = found.len();
    summary.languages = languages.into_iter().collect();
    summary.languages.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    summary.producer = producer.map(|(_, text)| text);
    Ok((found, summary))
}

/// The language and producer of a unit, from its root entry.
fn unit_identity(dwarf: &Dwarf<'_>, unit: &Unit<Reader<'_>>) -> (Option<gimli::DwLang>, Option<String>) {
    let mut entries = unit.entries();
    let Ok(Some((_, root))) = entries.next_dfs() else { return (None, None) };
    let language = match root.attr_value(gimli::DW_AT_language) {
        Ok(Some(AttributeValue::Language(language))) => Some(language),
        _ => None,
    };
    let producer = root
        .attr_value(gimli::DW_AT_producer)
        .ok()
        .flatten()
        .and_then(|value| dwarf.attr_string(unit, value).ok())
        .map(|text| text.to_string_lossy().into_owned());
    (language, producer)
}

/// What joins a scope and a name in `language`: `.` in Pascal, Modula and Ada, `::` elsewhere.
const fn separator(language: Option<gimli::DwLang>) -> &'static str {
    use gimli::constants as c;
    match language {
        Some(
            c::DW_LANG_Pascal83
            | c::DW_LANG_Modula2
            | c::DW_LANG_Modula3
            | c::DW_LANG_Ada83
            | c::DW_LANG_Ada95
            | c::DW_LANG_Ada2005
            | c::DW_LANG_Ada2012,
        ) => ".",
        _ => "::",
    }
}

/// The language as `query info` names it.
pub const fn language_name(language: Option<gimli::DwLang>) -> &'static str {
    use gimli::constants as c;
    match language {
        Some(c::DW_LANG_C89 | c::DW_LANG_C | c::DW_LANG_C99 | c::DW_LANG_C11 | c::DW_LANG_C17) => "c",
        Some(
            c::DW_LANG_C_plus_plus
            | c::DW_LANG_C_plus_plus_03
            | c::DW_LANG_C_plus_plus_11
            | c::DW_LANG_C_plus_plus_14
            | c::DW_LANG_C_plus_plus_17
            | c::DW_LANG_C_plus_plus_20,
        ) => "cpp",
        Some(c::DW_LANG_Pascal83) => "pascal",
        Some(c::DW_LANG_Rust) => "rust",
        Some(c::DW_LANG_Go) => "go",
        Some(c::DW_LANG_Ada83 | c::DW_LANG_Ada95 | c::DW_LANG_Ada2005 | c::DW_LANG_Ada2012) => "ada",
        Some(
            c::DW_LANG_Fortran77
            | c::DW_LANG_Fortran90
            | c::DW_LANG_Fortran95
            | c::DW_LANG_Fortran03
            | c::DW_LANG_Fortran08,
        ) => "fortran",
        Some(c::DW_LANG_Swift) => "swift",
        Some(c::DW_LANG_Zig) => "zig",
        Some(c::DW_LANG_Mips_Assembler) => "assembly",
        Some(_) => "other",
        None => "unknown",
    }
}

/// A subprogram with code whose name may come from the declaration it completes.
struct Pending {
    range: Range<u64>,
    name: Option<String>,
    linkage: Option<String>,
    declaration: Option<UnitOffset>,
}

/// The named functions of one unit, appended to `found`.
fn unit_subprograms(
    dwarf: &Dwarf<'_>,
    unit: &Unit<Reader<'_>>,
    language: Option<gimli::DwLang>,
    found: &mut Vec<Subprogram>,
) -> gimli::Result<()> {
    let (separator, language) = (separator(language), language_name(language));
    // The qualified name of every named scope and subprogram, for a definition that names the
    // declaration it completes (`DW_AT_specification`, `DW_AT_abstract_origin`).
    let mut names: HashMap<UnitOffset, String> = HashMap::new();
    let mut scopes: Vec<(isize, String)> = Vec::new();
    let mut pending = Vec::new();
    let mut depth = 0_isize;
    let mut entries = unit.entries();
    while let Some((delta, entry)) = entries.next_dfs()? {
        depth += delta;
        while scopes.last().is_some_and(|(at, _)| *at >= depth) {
            scopes.pop();
        }
        let scope = matches!(
            entry.tag(),
            gimli::DW_TAG_namespace
                | gimli::DW_TAG_class_type
                | gimli::DW_TAG_structure_type
                | gimli::DW_TAG_union_type
                | gimli::DW_TAG_interface_type
                | gimli::DW_TAG_module
        );
        if !scope && entry.tag() != gimli::DW_TAG_subprogram {
            continue;
        }
        let name = text(dwarf, unit, entry, gimli::DW_AT_name)
            .map(|name| qualify(scopes.last().map(|(_, scope)| scope.as_str()), &name, separator));
        if let Some(name) = &name {
            names.insert(entry.offset(), name.clone());
            // A nested procedure is named inside the one around it.
            scopes.push((depth, name.clone()));
        }
        if scope {
            continue;
        }
        let Some(range) = code_range(dwarf, unit, entry)? else { continue };
        let linkage = text(dwarf, unit, entry, gimli::DW_AT_linkage_name)
            .or_else(|| text(dwarf, unit, entry, gimli::DW_AT_MIPS_linkage_name));
        let declaration = [gimli::DW_AT_specification, gimli::DW_AT_abstract_origin].into_iter().find_map(|at| {
            match entry.attr_value(at) {
                Ok(Some(AttributeValue::UnitRef(offset))) => Some(offset),
                _ => None,
            }
        });
        pending.push(Pending { range, name, linkage, declaration });
    }
    for item in pending {
        let name = item.name.or_else(|| item.declaration.and_then(|at| names.get(&at).cloned())).or(item.linkage);
        if let Some(name) = name.filter(|name| !name.is_empty()) {
            found.push(Subprogram { range: item.range, name, language });
        }
    }
    Ok(())
}

/// `name` inside `scope`, unless it already names the scope itself.
fn qualify(scope: Option<&str>, name: &str, separator: &str) -> String {
    match scope {
        Some(scope) if !name.strip_prefix(scope).is_some_and(|rest| rest.starts_with(separator)) => {
            format!("{scope}{separator}{name}")
        }
        _ => name.to_owned(),
    }
}

/// A string attribute of `entry`.
pub fn text(
    dwarf: &Dwarf<'_>,
    unit: &Unit<Reader<'_>>,
    entry: &DebuggingInformationEntry<'_, '_, Reader<'_>>,
    at: gimli::DwAt,
) -> Option<String> {
    let value = entry.attr_value(at).ok()??;
    Some(dwarf.attr_string(unit, value).ok()?.to_string_lossy().into_owned())
}

/// The code of a subprogram: `low_pc..high_pc`, or the first of its `DW_AT_ranges` (the part a
/// compiler lists first holds the entry); none for a declaration or a function the linker dropped.
fn code_range(
    dwarf: &Dwarf<'_>,
    unit: &Unit<Reader<'_>>,
    entry: &DebuggingInformationEntry<'_, '_, Reader<'_>>,
) -> gimli::Result<Option<Range<u64>>> {
    let low = match entry.attr_value(gimli::DW_AT_low_pc)? {
        Some(value) => dwarf.attr_address(unit, value)?,
        None => None,
    };
    let range = if let Some(low) = low {
        let high = match entry.attr_value(gimli::DW_AT_high_pc)? {
            Some(AttributeValue::Addr(high)) => Some(high),
            Some(value @ AttributeValue::DebugAddrIndex(_)) => dwarf.attr_address(unit, value)?,
            Some(value) => value.udata_value().and_then(|length| low.checked_add(length)),
            None => None,
        };
        high.map(|high| low..high)
    } else if entry.attr_value(gimli::DW_AT_ranges)?.is_some() {
        dwarf.die_ranges(unit, entry)?.next()?.map(|range| range.begin..range.end)
    } else {
        None
    };
    // Code a linker dropped keeps its unit's entry with address 0.
    Ok(range.filter(|range| range.start != 0 && range.start < range.end))
}

#[cfg(test)]
mod tests {
    use super::{language_name, qualify, separator};

    #[test]
    fn names_are_qualified_once_with_the_language_separator() {
        let pascal = separator(Some(gimli::DW_LANG_Pascal83));
        assert_eq!(qualify(Some("TShape"), "Area", pascal), "TShape.Area");
        assert_eq!(qualify(Some("TShape"), "TShape.Area", pascal), "TShape.Area");
        assert_eq!(qualify(None, "Total", pascal), "Total");
        let c = separator(Some(gimli::DW_LANG_C_plus_plus_14));
        assert_eq!(qualify(Some("ns::Box"), "size", c), "ns::Box::size");
        // A name that only starts like the scope is still qualified.
        assert_eq!(qualify(Some("ns"), "nsx", c), "ns::nsx");
        assert_eq!(language_name(Some(gimli::DW_LANG_Pascal83)), "pascal");
        assert_eq!(language_name(Some(gimli::DW_LANG_C11)), "c");
        assert_eq!(language_name(None), "unknown");
    }
}
