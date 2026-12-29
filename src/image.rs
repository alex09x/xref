/*
 * xref — Ultra blazing fast cross-references of an x86-64 ELF binary
 * Copyright (c) 2026 Alexander Panasenko
 *
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! The ELF image: loadable segments for reads by virtual address, the exact function ranges of
//! `.eh_frame`, the pointers relative relocations store in data and the imported symbol slots.

use std::error::Error;
use std::ops::Range;
use std::path::Path;

use gimli::{BaseAddresses, CieOrFde, EhFrame, LittleEndian, UnwindSection};
use object::{Object, ObjectSection, ObjectSegment, ObjectSymbol, ObjectSymbolTable, RelocationTarget, SymbolKind};

pub struct Segment {
    pub va: u64,
    pub offset: usize,
    pub size: usize,
}

#[derive(Default)]
pub struct Image {
    pub data: Vec<u8>,
    pub segments: Vec<Segment>,
    /// Sorted, deduplicated function ranges.
    pub functions: Vec<Range<u64>>,
    /// `(place, target)` of every relative relocation, sorted by place.
    pub pointers: Vec<(u64, u64)>,
    /// `(place, symbol)` of every relocation naming a dynamic symbol (GOT and PLT slots).
    pub imports: Vec<(u64, String)>,
    /// `(address, name)` of the function symbols a non-stripped binary keeps, sorted.
    pub symbols: Vec<(u64, String)>,
    pub metadata: crate::image_format::Metadata,
}

/// Byte offsets of every occurrence of `needle` in `haystack`.
pub fn occurrences(haystack: &[u8], needle: &[u8]) -> Vec<usize> {
    occurrence_iter(haystack, needle).collect()
}

pub fn occurrence_iter<'a>(haystack: &'a [u8], needle: &'a [u8]) -> impl Iterator<Item = usize> + 'a {
    let mut from = 0;
    std::iter::from_fn(move || {
        let (&first, rest) = needle.split_first()?;
        while let Some(index) = haystack[from..].iter().position(|byte| *byte == first) {
            let at = from + index;
            from = at + 1;
            if haystack[at + 1..].starts_with(rest) {
                return Some(at);
            }
        }
        None
    })
}

fn parse_eh_frame_section(
    file: &object::File<'_>,
    section: &object::Section<'_, '_>,
) -> Result<Vec<Range<u64>>, Box<dyn Error>> {
    let mut eh_frame = EhFrame::new(section.data()?, LittleEndian);
    eh_frame.set_address_size(if file.is_64() { 8 } else { 4 });
    let mut bases = BaseAddresses::default().set_eh_frame(section.address());
    if let Some(text) = file.section_by_name(".text") {
        bases = bases.set_text(text.address());
    }
    let mut functions = Vec::new();
    let mut entries = eh_frame.entries(&bases);
    while let Some(entry) = entries.next()? {
        if let CieOrFde::Fde(partial) = entry {
            let fde = partial.parse(EhFrame::cie_from_offset)?;
            if fde.len() > 0 {
                let end = fde.initial_address().checked_add(fde.len()).ok_or("function range overflow")?;
                functions.push(fde.initial_address()..end);
            }
        }
    }
    functions.sort_by_key(|range| (range.start, range.end));
    functions.dedup();
    Ok(functions)
}

/// The functions `.debug_frame` bounds: Free Pascal writes its unwind entries there, not to
/// `.eh_frame`. Its addresses are absolute.
fn parse_debug_frame_section(section: &object::Section<'_, '_>) -> Result<Vec<Range<u64>>, Box<dyn Error>> {
    let mut debug_frame = gimli::DebugFrame::new(section.data()?, LittleEndian);
    debug_frame.set_address_size(8);
    let bases = BaseAddresses::default();
    let mut entries = debug_frame.entries(&bases);
    let mut found = Vec::new();
    while let Some(entry) = entries.next()? {
        if let CieOrFde::Fde(partial) = entry {
            let fde = partial.parse(gimli::DebugFrame::cie_from_offset)?;
            found.push((fde.initial_address(), fde.len()));
        }
    }
    // Free Pascal 3.2.2 pads each FDE to put its initial location on 8 bytes: read as the standard
    // says, every address is shifted 32 bits up and its high half is in the length.
    if found.len() > 1 && found.iter().all(|(start, _)| start.trailing_zeros() >= 32) {
        for (start, len) in &mut found {
            (*start, *len) = ((*start >> 32) | ((*len & 0xffff_ffff) << 32), *len >> 32);
        }
    }
    let mut functions = Vec::new();
    for (start, len) in found {
        if len > 0 && start != 0 {
            functions.push(start..start.checked_add(len).ok_or("function range overflow")?);
        }
    }
    functions.sort_by_key(|range| (range.start, range.end));
    functions.dedup();
    Ok(functions)
}

/// Adds the DWARF subprograms that no unwind entry covers, inside executable code, to `functions`;
/// returns their sorted starts.
fn add_subprogram_ranges(
    functions: &mut Vec<Range<u64>>,
    subprograms: &[crate::debug_info::Subprogram],
    code: &[Range<u64>],
) -> Vec<u64> {
    let mut added = Vec::new();
    for range in subprograms.iter().map(|subprogram| &subprogram.range) {
        if !code.iter().any(|code| code.start <= range.start && range.end <= code.end) {
            continue;
        }
        let end = functions.partition_point(|function| function.start < range.end);
        let overlaps = functions[..end].iter().rev().take(64).any(|function| function.end > range.start);
        if !overlaps && added.last() != Some(range) {
            added.push(range.clone());
        }
    }
    let mut starts: Vec<u64> = added.iter().map(|range| range.start).collect();
    starts.sort_unstable();
    starts.dedup();
    functions.extend(added);
    functions.sort_by_key(|range| (range.start, range.end));
    functions.dedup();
    starts
}

/// The 32-bit value at `va` in the file-backed `segments` of `data`.
fn slot_u32(data: &[u8], segments: &[Segment], va: u64) -> Option<u32> {
    let segment = segments.iter().find(|s| va >= s.va && va + 4 <= s.va + s.size as u64)?;
    let at = segment.offset + usize::try_from(va - segment.va).ok()?;
    Some(u32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?))
}

type UnwindFunctions = (Vec<Range<u64>>, Option<&'static str>);

/// Whether an ELF relocation of this type stores the load base plus its addend.
const fn relative(r_type: u32, architecture: object::Architecture) -> bool {
    match architecture {
        object::Architecture::Aarch64 => r_type == object::elf::R_AARCH64_RELATIVE,
        object::Architecture::I386 => r_type == object::elf::R_386_RELATIVE,
        _ => r_type == object::elf::R_X86_64_RELATIVE,
    }
}

type Slots = (Vec<(u64, u64)>, Vec<(u64, String)>);

/// The `(place, target)` pointers relative relocations store and the `(place, symbol)` slots
/// symbol relocations fill (`R_386_JUMP_SLOT` and `R_386_GLOB_DAT` on i386).
fn dynamic_slots(file: &object::File<'_>, data: &[u8], segments: &[Segment]) -> Slots {
    let architecture = file.architecture();
    let symbols = file.dynamic_symbol_table();
    let (mut pointers, mut imports) = (Vec::new(), Vec::new());
    for (place, relocation) in file.dynamic_relocations().into_iter().flatten() {
        match relocation.target() {
            RelocationTarget::Symbol(index) => {
                let name = symbols.as_ref().and_then(|table| table.symbol_by_index(index).ok()?.name().ok());
                imports.push((place, name.unwrap_or("?").to_owned()));
            }
            _ if matches!(relocation.flags(), object::RelocationFlags::Elf { r_type } if relative(r_type, architecture)) =>
            {
                // An i386 `R_386_RELATIVE` keeps its addend in the slot: the target at base 0.
                let target = if relocation.has_implicit_addend() {
                    slot_u32(data, segments, place).map_or(0, u64::from)
                } else {
                    relocation.addend().cast_unsigned()
                };
                pointers.push((place, target));
            }
            _ => {}
        }
    }
    (pointers, imports)
}

fn function_ranges(file: &object::File<'_>, require_eh_frame: bool) -> Result<UnwindFunctions, Box<dyn Error>> {
    let Some(section) = file.section_by_name(".eh_frame") else {
        if let Some(section) = file.section_by_name(".debug_frame")
            && let Ok(functions) = parse_debug_frame_section(&section)
            && !functions.is_empty()
        {
            return Ok((functions, None));
        }
        // The DWARF subprograms may still bound the functions: `parse_inner` decides.
        return Ok((Vec::new(), Some("missing_eh_frame")));
    };
    match parse_eh_frame_section(file, &section) {
        Ok(functions) => Ok((functions, None)),
        Err(err) if require_eh_frame => Err(err),
        Err(_) => Ok((Vec::new(), Some("invalid_eh_frame"))),
    }
}

/// A Mach-O built with compact unwind only (as Unity's `GameAssembly` is) is bounded by its
/// `LC_FUNCTION_STARTS`, each function ending where the next begins.
fn bound_by_function_starts(functions: &mut Vec<Range<u64>>, metadata: &mut crate::image_format::Metadata) {
    if functions.is_empty() && metadata.kind == crate::image_format::Kind::MachO && !metadata.function_starts.is_empty()
    {
        *functions = crate::macho::arm64::ranges_from_starts(&metadata.function_starts, &metadata.code_ranges);
        metadata.warn("function_ends_at_next_function_start");
    }
}

impl Image {
    pub fn load(path: &Path) -> Result<Self, Box<dyn Error>> {
        // `FILE!NAME` opens a member FILE carries: a bundle entry (#411) or a recovered assembly (#412).
        Self::from_bytes(path, crate::members::read(path)?)
    }

    /// The image in `data`, the bytes of `path`: the slice of a universal Mach-O, with the names
    /// the files next to it give.
    pub fn from_bytes(path: &Path, data: Vec<u8>) -> Result<Self, Box<dyn Error>> {
        let (data, universal) = crate::macho::fat::thin(data)?;
        let mut image = Self::with_slice(Self::parse(data)?, universal)?;
        // A .NET assembly's portable PDB sits next to it (#343).
        crate::dotnet::attach_pdb(&mut image, path);
        // A Unity IL2CPP game names its methods in global-metadata.dat (#350).
        crate::il2cpp::attach(&mut image, path);
        Ok(image)
    }

    /// Records the universal binary the image was read from, or checks `--arch` on a thin one.
    fn with_slice(mut image: Self, universal: Option<crate::macho::fat::Universal>) -> Result<Self, Box<dyn Error>> {
        match universal {
            Some(universal) => image.metadata.universal = Some(universal),
            None => crate::macho::fat::check_thin(image.metadata.arm64)?,
        }
        Ok(image)
    }

    pub fn parse(data: Vec<u8>) -> Result<Self, Box<dyn Error>> {
        Self::parse_inner(data, true)
    }

    pub fn parse_for_live(data: Vec<u8>) -> Result<Self, Box<dyn Error>> {
        Self::parse_inner(data, false)
    }

    /// The image for profile commands: an arm64 Mach-O too, read for attribution only.
    pub fn load_for_profile(path: &Path) -> Result<Self, Box<dyn Error>> {
        let (data, universal) = crate::macho::fat::thin(crate::members::read(path)?)?;
        let image = if crate::macho::arm64::is_arm64(&data) {
            crate::macho::arm64::profile_image(data)?
        } else {
            Self::parse(data)?
        };
        let mut image = Self::with_slice(image, universal)?;
        crate::il2cpp::attach(&mut image, path);
        Ok(image)
    }

    /// Read code as this image's in the whole process: the registers of its calling convention
    /// (#301) and the bitness of its decoder (#349).
    pub fn set_process_mode(&self) {
        crate::abi::set(crate::abi::of(self));
        crate::scan::set_bitness(self.metadata.bitness());
    }

    /// The image without requiring `.eh_frame`, for commands that read only segments and sections
    /// (`deps`, `data`): a static Go binary has no unwind tables, and then no function ranges.
    pub fn load_without_functions(path: &Path) -> Result<Self, Box<dyn Error>> {
        let (data, universal) = crate::macho::fat::thin(crate::members::read(path)?)?;
        Self::with_slice(Self::parse_inner(data, false)?, universal)
    }

    fn parse_inner(data: Vec<u8>, require_eh_frame: bool) -> Result<Self, Box<dyn Error>> {
        // A Windows image: sections, `.pdata`, imports and base relocations.
        if crate::pe::is_pe(&data) {
            return crate::pe::image(data);
        }
        // An arm64 Mach-O has no DWARF unwind table to bound its functions: its function starts do.
        if crate::macho::arm64::is_arm64(&data) {
            return crate::macho::arm64::code_image(data);
        }
        let file = crate::image_format::parse(&data)?;
        let segments = file
            .segments()
            .filter(|segment| segment.file_range().1 > 0)
            .map(|segment| {
                let (offset, size) = segment.file_range();
                if offset.checked_add(size).is_none_or(|end| end > data.len() as u64)
                    || segment.address().checked_add(size).is_none()
                {
                    return Err("segment range overflow".into());
                }
                Ok(Segment { va: segment.address(), offset: usize::try_from(offset)?, size: usize::try_from(size)? })
            })
            .collect::<Result<Vec<_>, Box<dyn Error>>>()?;
        let (mut functions, unwind_warning) = function_ranges(&file, require_eh_frame)?;
        let mut metadata = crate::image_format::metadata(&file, &data, &segments, &functions)?;
        metadata.arm64 = file.architecture() == object::Architecture::Aarch64;
        metadata.i386 = file.architecture() == object::Architecture::I386;
        metadata.got = crate::i386::got::Got::of(&file, &data, &metadata);
        metadata.debug_frame = !functions.is_empty() && file.section_by_name(".eh_frame").is_none();
        if file.section_by_name(".fpcdata").is_some() || file.section_by_name("fpc.resources").is_some() {
            metadata.pascal = crate::image_format::Pascal::Fpc;
        }
        if let Some(warning) = unwind_warning {
            metadata.warn(warning);
        }
        let (mut pointers, mut imports) = dynamic_slots(&file, &data, &segments);
        // A malformed packed-relocation table must not make the whole binary unreadable: keep every
        // other analysis and report that relocated pointers from RELR are missing.
        match crate::relr::collect(&file, &data, &segments) {
            Ok(relr) => pointers.extend(relr),
            Err(_) => metadata.warn("relr_table_malformed_ignored"),
        }
        if let object::File::MachO64(macho) = &file {
            (imports, pointers) = crate::macho::link(macho, &data, &mut metadata)?;
        }
        pointers.sort_unstable();
        pointers.dedup();
        imports.sort_unstable();
        let mut symbols: Vec<(u64, String)> = file
            .symbols()
            .filter(|symbol| symbol.kind() == SymbolKind::Text && symbol.address() != 0)
            .filter_map(|symbol| Some((symbol.address(), symbol.name().ok()?.to_owned())))
            .collect();
        // Without `.symtab` function names, the DWARF of an ELF still names and bounds them. A Free
        // Pascal `.symtab` holds mangled upper-case names: where DWARF names a routine, its name wins.
        let fpc = metadata.pascal == crate::image_format::Pascal::Fpc;
        if (symbols.is_empty() || fpc) && metadata.kind == crate::image_format::Kind::Elf {
            match crate::debug_info::subprograms(&file) {
                Ok(Some((subprograms, summary, expanded))) if !subprograms.is_empty() => {
                    metadata.expanded_debug = expanded;
                    metadata.subprogram_ranges =
                        add_subprogram_ranges(&mut functions, &subprograms, &metadata.code_ranges);
                    let named: std::collections::BTreeSet<u64> =
                        subprograms.iter().map(|subprogram| subprogram.range.start).collect();
                    symbols.retain(|(va, _)| !named.contains(va));
                    symbols.extend(subprograms.into_iter().map(|subprogram| (subprogram.range.start, subprogram.name)));
                    symbols.sort_unstable();
                    symbols.dedup();
                    if summary.skipped_units > 0 {
                        metadata.warn("debug_info_units_malformed_skipped");
                    }
                    metadata.debug_info = Some(summary);
                }
                Ok(_) => {}
                Err(_) => metadata.warn("debug_info_malformed_ignored"),
            }
        }
        // The rest of a Free Pascal `.symtab` (routines without DWARF) reads as the names it encodes.
        if fpc {
            metadata.fpc_symbols = crate::pascal::symtab::readable(&mut symbols);
        }
        bound_by_function_starts(&mut functions, &mut metadata);
        if require_eh_frame && functions.is_empty() && unwind_warning == Some("missing_eh_frame") {
            return Err("no .eh_frame section".into());
        }
        symbols.sort_unstable();
        // A position-dependent executable has no relocations to say where data holds pointers.
        let position_dependent = file.kind() == object::ObjectKind::Executable;
        drop(file);
        let mut image = Self { data, segments, functions, pointers, imports, symbols, metadata };
        let has_thunks =
            image.metadata.pascal == crate::image_format::Pascal::Fpc && !image.metadata.i386 && !image.metadata.arm64;
        let thunks = if has_thunks { crate::adjust_thunks::add(&mut image) } else { Vec::new() };
        if image.pointers.is_empty() && position_dependent && image.metadata.kind == crate::image_format::Kind::Elf {
            image.pointers = crate::abs_pointers::scan_width(
                &image.data,
                &image.metadata.load_segments,
                &image.functions,
                image.metadata.pointer_size(),
            );
            image.metadata.scanned_pointers = image.pointers.len();
        }
        // A Free Pascal binary with neither still names some methods in its RTTI.
        if image.symbols.is_empty() && image.metadata.pascal == crate::image_format::Pascal::Fpc {
            image.symbols = crate::pascal::names::rtti_names(&image);
            image.metadata.rtti_names = image.symbols.len();
        }
        crate::adjust_thunks::name(&mut image, &thunks);
        Ok(image)
    }

    /// `len` bytes at virtual address `va`, when one segment holds them.
    pub fn read(&self, va: u64, len: usize) -> Option<&[u8]> {
        let virtual_len = u64::try_from(len).ok()?;
        let segment =
            self.segments.iter().find(|segment| match (va.checked_sub(segment.va), u64::try_from(segment.size)) {
                (Some(delta), Ok(size)) => delta.checked_add(virtual_len).is_some_and(|end| end <= size),
                _ => false,
            })?;
        let offset = usize::try_from(va.checked_sub(segment.va)?).ok()?;
        let start = segment.offset.checked_add(offset)?;
        self.data.get(start..start.checked_add(len)?)
    }

    pub fn read_u64(&self, va: u64) -> Option<u64> {
        Some(u64::from_le_bytes(self.read(va, 8)?.try_into().ok()?))
    }

    pub fn read_u32(&self, va: u64) -> Option<u32> {
        Some(u32::from_le_bytes(self.read(va, 4)?.try_into().ok()?))
    }

    /// The pointer at `va`: 8 bytes, or 4 on a 32-bit image.
    pub fn read_pointer(&self, va: u64) -> Option<u64> {
        if self.metadata.i386 { self.read_u32(va).map(u64::from) } else { self.read_u64(va) }
    }

    /// The function containing `addr` (the innermost one when ranges nest).
    pub fn function_at(&self, addr: u64) -> Option<Range<u64>> {
        let end = self.functions.partition_point(|range| range.start <= addr);
        self.functions[..end].iter().rev().take(64).find(|range| range.contains(&addr)).cloned()
    }

    /// The `.eh_frame` function containing `addr`, or a synthetic range up to the next function.
    pub fn function_or_span(&self, addr: u64, to: Option<u64>) -> Option<Range<u64>> {
        if let Some(f) = self.function_at(addr) {
            return Some(f);
        }
        if self.metadata.kind == crate::image_format::Kind::MachO {
            let section = self.metadata.code_ranges.iter().find(|r| r.contains(&addr))?;
            let next = self.metadata.function_starts.iter().copied().find(|&s| s > addr).unwrap_or(section.end);
            let end = next.min(section.end).min(addr.saturating_add(0x1000));
            let end = to.unwrap_or(end).min(end);
            return (addr < end).then_some(addr..end);
        }
        let seg = self.segments.iter().find(|s| addr >= s.va && addr < s.va + s.size as u64)?;
        let seg_end = seg.va + seg.size as u64;
        let next = self.functions.iter().find(|f| f.start > addr).map_or(seg_end, |f| f.start);
        Some(addr..to.unwrap_or_else(|| next.min(seg_end).min(addr + 0x1000)))
    }

    /// Bytes of a function range.
    pub fn code(&self, function: &Range<u64>) -> Option<&[u8]> {
        self.read(function.start, usize::try_from(function.end - function.start).ok()?)
    }

    /// What a data slot holds: an imported symbol or a relocated pointer.
    pub fn slot(&self, place: u64) -> Option<Slot<'_>> {
        if let Ok(index) = self.imports.binary_search_by_key(&place, |(at, _)| *at) {
            return Some(Slot::Import(&self.imports[index].1));
        }
        let index = self.pointers.binary_search_by_key(&place, |(at, _)| *at).ok()?;
        Some(Slot::Pointer(self.pointers[index].1))
    }

    /// Virtual addresses of every occurrence of `needle` in the loadable segments.
    pub fn find(&self, needle: &[u8]) -> Vec<u64> {
        let mut found = Vec::new();
        for segment in self.searchable_segments() {
            let Some(bytes) = self.data.get(segment.offset..segment.offset + segment.size) else { continue };
            found.extend(occurrences(bytes, needle).into_iter().map(|at| segment.va + at as u64));
        }
        found.sort_unstable();
        found.dedup();
        found
    }

    /// `find`, or `None` when `needle` occurs more than `max` times (nothing more is collected).
    pub fn find_at_most(&self, needle: &[u8], max: usize) -> Option<Vec<u64>> {
        let mut found = Vec::new();
        for segment in self.searchable_segments() {
            let Some(bytes) = self.data.get(segment.offset..segment.offset + segment.size) else { continue };
            for at in occurrence_iter(bytes, needle) {
                if found.len() == max {
                    return None;
                }
                found.push(segment.va + at as u64);
            }
        }
        found.sort_unstable();
        found.dedup();
        Some(found)
    }
    pub fn searchable_segments(&self) -> impl Iterator<Item = &Segment> {
        self.segments.iter().filter(|s| !self.metadata.search_excluded.iter().any(|r| r.contains(&s.va)))
    }

    /// Printable preview at `va` plus whether its byte length is self-delimited (`true` for
    /// NUL-terminated C strings or length-prefixed rustc format pieces; `false` for packed `.rodata`).
    pub fn rodata_preview(&self, va: u64) -> Option<(String, bool)> {
        let bytes = self.read(va, 64).or_else(|| self.read(va, 8))?;
        let printable = |slice: &[u8]| slice.iter().all(|b| (0x20..0x7f).contains(b));
        let length = usize::from(bytes[0]);
        if (2..bytes.len()).contains(&length)
            && printable(&bytes[1..=length])
            && (bytes[0] < 0x20 || bytes.get(1 + length).is_some_and(|&b| b < 0x20))
        {
            return Some((String::from_utf8_lossy(&bytes[1..=length]).into_owned(), true));
        }
        let run = bytes.iter().take_while(|b| (0x20..0x7f).contains(*b)).count();
        (run >= 4).then(|| (String::from_utf8_lossy(&bytes[..run]).into_owned(), bytes.get(run) == Some(&0)))
    }

    /// A short printable preview of the bytes at `va`: a C string, or a rustc format piece whose
    /// first byte is its length.
    pub fn preview(&self, va: u64) -> Option<String> {
        self.rodata_preview(va).map(|(s, _)| s)
    }
}

pub enum Slot<'a> {
    Import(&'a str),
    Pointer(u64),
}

#[cfg(test)]
mod tests {
    use super::occurrences;

    #[test]
    fn occurrences_include_overlapping_matches() {
        assert_eq!(occurrences(b"abababa", b"aba"), [0, 2, 4]);
        assert_eq!(occurrences(b"some text\0some text", b"some text"), [0, 10]);
        assert_eq!(occurrences(b"abc", b""), Vec::<usize>::new());
    }

    #[test]
    fn subprograms_no_unwind_entry_covers_become_functions() {
        let subprogram = |range: std::ops::Range<u64>| crate::debug_info::Subprogram {
            range,
            name: String::new(),
            language: "pascal",
        };
        let mut functions = vec![0x1000..0x1040, 0x1080..0x10c0];
        let subprograms = [0x1000..0x1040, 0x1040..0x1080, 0x1090..0x10a0, 0x9000..0x9010].map(subprogram);
        // Covered (the same range, or one inside an unwind entry) or outside code: not added.
        let code = [0x1000..0x2000, 0x8000..0x8010];
        assert_eq!(super::add_subprogram_ranges(&mut functions, &subprograms, &code), [0x1040]);
        assert_eq!(functions, [0x1000..0x1040, 0x1040..0x1080, 0x1080..0x10c0]);
    }

    /// A Mach-O with compact unwind only is bounded by its function starts (#350).
    #[test]
    fn a_compact_unwind_mach_o_is_bounded_by_function_starts() {
        let mut metadata = crate::image_format::Metadata {
            kind: crate::image_format::Kind::MachO,
            function_starts: vec![0x1000, 0x1010],
            code_ranges: vec![0x1000..0x1020, 0x3000..0x3010],
            ..crate::image_format::Metadata::default()
        };
        let mut functions = Vec::new();
        super::bound_by_function_starts(&mut functions, &mut metadata);
        assert_eq!(functions, [0x1000..0x1010, 0x1010..0x1020]);
        assert!(metadata.warnings.contains(&"function_ends_at_next_function_start"));
    }
}
