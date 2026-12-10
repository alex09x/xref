/*
 * XRef — PE32+ x86-64 input: Windows executables and DLLs (#277)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A PE32+ image is read like an ELF one. Sections give the segments; the exception directory
//! (`.pdata`) bounds the functions that have unwind entries; the import directory names the IAT
//! slots; base relocations (`DIR64`) say where data holds pointers; exports name functions. A leaf
//! function without an unwind entry starts at the entry point, an export, a relocated pointer or a
//! direct call target, and is taken to end where the next function starts. Starting with v0.13.0
//! a PE32 i386 image is read the same way for navigation: it has no `.pdata`, so every function
//! is such a leaf, and its IAT slots and `HIGHLOW` relocated pointers are 32-bit (#349).

use std::error::Error;
use std::ops::Range;

use object::LittleEndian as LE;
use object::pe;
use object::read::pe::{ExportTarget, ImageNtHeaders, ImageOptionalHeader, Import, PeFile, PeFile32, PeFile64};

use crate::image::{Image, Segment};
use crate::image_format::{InputError, Kind, LoadSegment, Metadata};

pub mod thunks;

/// The longest a function without an unwind entry is taken to run.
const MAX_SPAN: u64 = 0x1_0000;

/// Whether `data` is a PE image (`MZ`, then `PE\0\0` where the DOS header says).
pub fn is_pe(data: &[u8]) -> bool {
    let Some(offset) = data.get(0x3c..0x40).and_then(|b| b.try_into().ok()).map(u32::from_le_bytes) else {
        return false;
    };
    let offset = offset as usize;
    data.starts_with(b"MZ") && data.get(offset..offset.saturating_add(4)) == Some(b"PE\0\0".as_slice())
}

/// The optional header magic: 0x10b for PE32, 0x20b for PE32+.
fn optional_magic(data: &[u8]) -> Option<u16> {
    let offset = data.get(0x3c..0x40).and_then(|b| b.try_into().ok()).map(u32::from_le_bytes)? as usize;
    data.get(offset.checked_add(24)?..offset.checked_add(26)?).and_then(|b| b.try_into().ok()).map(u16::from_le_bytes)
}

/// The image of a PE32+ x86-64 executable or DLL.
pub fn image(data: Vec<u8>) -> Result<Image, Box<dyn Error>> {
    // A .NET assembly (PE32 or PE32+): its metadata and IL (#343).
    if crate::dotnet::is_managed(&data) {
        return crate::dotnet::image(data);
    }
    native_image(data)
}

/// The image of a PE32+ x86-64 executable or DLL, from its native code; also the native code of a
/// `ReadyToRun` .NET assembly.
pub fn native_image(data: Vec<u8>) -> Result<Image, Box<dyn Error>> {
    let parts = read(&data)?;
    let mut image = Image {
        data,
        segments: parts.segments,
        functions: parts.functions,
        pointers: Vec::new(),
        imports: parts.imports,
        symbols: parts.symbols,
        metadata: parts.metadata,
    };
    // A relocated slot holds the target's address at the preferred base.
    image.pointers = parts.relocated.iter().filter_map(|&place| Some((place, image.read_pointer(place)?))).collect();
    image.pointers.sort_unstable();
    image.pointers.dedup();
    add_leaf_functions(&mut image);
    // An image linked at a fixed base (Delphi's) keeps no relocations: its data is scanned for the
    // starts of functions, as a position-dependent ELF's is.
    if image.pointers.is_empty() {
        image.pointers = crate::abs_pointers::scan_width(
            &image.data,
            &image.metadata.load_segments,
            &image.functions,
            image.metadata.pointer_size(),
        );
        image.metadata.scanned_pointers = image.pointers.len();
    }
    // A Delphi image names its methods in its classes' method tables (#336).
    if image.metadata.pascal == crate::image_format::Pascal::Delphi {
        let taken: std::collections::HashSet<u64> = image.symbols.iter().map(|(at, _)| *at).collect();
        let names: Vec<(u64, String)> =
            crate::pascal::names::rtti_names(&image).into_iter().filter(|(at, _)| !taken.contains(at)).collect();
        image.metadata.rtti_names = names.len();
        image.symbols.extend(names);
        // The System helpers, inferred from the shape of their code (#372).
        let taken: std::collections::HashSet<u64> = image.symbols.iter().map(|(at, _)| *at).collect();
        let helpers: Vec<(u64, String)> =
            crate::pascal::delphi_rtl::rtl_names(&image).into_iter().filter(|(at, _)| !taken.contains(at)).collect();
        image.metadata.rtl_names = helpers.len();
        image.symbols.extend(helpers);
        image.symbols.sort_unstable();
    }
    Ok(image)
}

struct Parts {
    segments: Vec<Segment>,
    functions: Vec<Range<u64>>,
    imports: Vec<(u64, String)>,
    symbols: Vec<(u64, String)>,
    relocated: Vec<u64>,
    metadata: Metadata,
}

fn read(data: &[u8]) -> Result<Parts, Box<dyn Error>> {
    // A PE32 i386 image is read for navigation: no `.pdata`, 32-bit IAT slots and pointers (#349).
    if optional_magic(data) == Some(pe::IMAGE_NT_OPTIONAL_HDR32_MAGIC) {
        let file = PeFile32::parse(data).map_err(|e| InputError::invalid(e.to_string()))?;
        if file.nt_headers().file_header.machine.get(LE) != pe::IMAGE_FILE_MACHINE_I386 {
            return Err(InputError::unsupported("a PE32 image of another machine than i386").into());
        }
        return read_file(&file, data, true);
    }
    let file = PeFile64::parse(data).map_err(|e| InputError::invalid(e.to_string()))?;
    // A ReadyToRun image keys its machine with its target OS.
    let machine = file.nt_headers().file_header.machine.get(LE);
    if crate::dotnet::r2r::machine(machine) != crate::dotnet::r2r::Machine::X64 {
        return Err(InputError::unsupported("a PE32+ image of another machine than x86-64").into());
    }
    read_file(&file, data, false)
}

/// The parts of a PE32+ x86-64 image, or of a PE32 i386 one when `i386`.
fn read_file<Pe: ImageNtHeaders>(file: &PeFile<'_, Pe>, data: &[u8], i386: bool) -> Result<Parts, Box<dyn Error>> {
    let base = file.nt_headers().optional_header().image_base();
    // Every address is the base plus a 32-bit RVA and a 32-bit size at most.
    if base.checked_add(1 << 33).is_none() {
        return Err(InputError::invalid(format!("image base {base:#x} leaves no room for the image")).into());
    }
    let sections = file.section_table();
    let (mut segments, mut load_segments, mut code_ranges) = (Vec::new(), Vec::new(), Vec::new());
    for section in sections.iter() {
        let va = base + u64::from(section.virtual_address.get(LE));
        let virtual_size = u64::from(section.virtual_size.get(LE));
        let raw = u64::from(section.size_of_raw_data.get(LE));
        // Raw data past the virtual size is file alignment padding.
        let file_size = if virtual_size == 0 { raw } else { raw.min(virtual_size) };
        let offset = u64::from(section.pointer_to_raw_data.get(LE));
        let characteristics = section.characteristics.get(LE);
        let executable = characteristics & pe::IMAGE_SCN_MEM_EXECUTE != 0;
        let writable = characteristics & pe::IMAGE_SCN_MEM_WRITE != 0;
        if file_size > 0 && offset.checked_add(file_size).is_some_and(|end| end <= data.len() as u64) {
            segments.push(Segment { va, offset: usize::try_from(offset)?, size: usize::try_from(file_size)? });
        }
        let mem_size = virtual_size.max(file_size);
        load_segments.push(LoadSegment { va, file_offset: offset, file_size, mem_size, executable, writable });
        if executable {
            code_ranges.push(va..va + mem_size);
        }
    }
    let directories = file.data_directories();
    let mut functions = Vec::new();
    // On x86 the exception directory holds no function table.
    if !i386
        && let Some(directory) = directories.get(pe::IMAGE_DIRECTORY_ENTRY_EXCEPTION)
        && let Ok(bytes) = directory.data(data, &sections)
    {
        for entry in bytes.as_chunks::<12>().0 {
            let word =
                |at: usize| u64::from(u32::from_le_bytes([entry[at], entry[at + 1], entry[at + 2], entry[at + 3]]));
            let (begin, end) = (word(0), word(4));
            if begin < end {
                functions.push(base + begin..base + end);
            }
        }
    }
    functions.sort_by_key(|range| (range.start, range.end));
    functions.dedup();
    let imports = imports(file, base, if i386 { 4 } else { 8 });
    let mut relocated = Vec::new();
    let pointer_type = if i386 { pe::IMAGE_REL_BASED_HIGHLOW } else { pe::IMAGE_REL_BASED_DIR64 };
    if let Ok(Some(mut blocks)) = directories.relocation_blocks(data, &sections) {
        while let Ok(Some(block)) = blocks.next() {
            relocated.extend(block.filter(|r| r.typ == pointer_type).map(|r| base + u64::from(r.virtual_address)));
        }
    }
    let mut symbols = Vec::new();
    match file.export_table() {
        Ok(Some(table)) => {
            for export in table.exports()? {
                if let (Some(name), ExportTarget::Address(rva)) = (export.name, export.target) {
                    symbols.push((base + u64::from(rva), String::from_utf8_lossy(name).into_owned()));
                }
            }
        }
        Ok(None) => {}
        // A directory at an unaligned address (`lld-link` writes one) is read byte by byte.
        Err(_) => {
            if let Some(directory) = directories.get(pe::IMAGE_DIRECTORY_ENTRY_EXPORT) {
                symbols = exports_unaligned(data, &sections, base, directory.virtual_address.get(LE));
            }
        }
    }
    symbols.sort_unstable();
    let entry = file.nt_headers().optional_header().address_of_entry_point();
    // Delphi and C++Builder keep their delay-load import data in `.didata`.
    let delphi = sections.iter().any(|section| section.name.starts_with(b".didata"));
    let metadata = Metadata {
        kind: Kind::Pe,
        pascal: if delphi { crate::image_format::Pascal::Delphi } else { crate::image_format::Pascal::None },
        base,
        entry: (entry != 0).then(|| base + u64::from(entry)),
        code_ranges,
        load_segments,
        exports: symbols.iter().map(|(at, _)| *at).collect(),
        i386,
        ..Metadata::default()
    };
    Ok(Parts { segments, functions, imports, symbols, relocated, metadata })
}

/// The IAT slots of the import directory with the functions they hold, up to the first entry that
/// cannot be read.
fn imports<Pe: ImageNtHeaders>(file: &PeFile<'_, Pe>, base: u64, slot_size: u64) -> Vec<(u64, String)> {
    let mut imports = Vec::new();
    let Ok(Some(table)) = file.import_table() else { return imports };
    let Ok(mut descriptors) = table.descriptors() else { return imports };
    while let Ok(Some(descriptor)) = descriptors.next() {
        let library = table.name(descriptor.name.get(LE)).map(String::from_utf8_lossy).unwrap_or_default();
        let iat = descriptor.first_thunk.get(LE);
        let lookup = descriptor.original_first_thunk.get(LE);
        let Ok(mut thunks) = table.thunks(if lookup == 0 { iat } else { lookup }) else { continue };
        let mut slot = base + u64::from(iat);
        while let Ok(Some(thunk)) = thunks.next::<Pe>() {
            let name = match table.import::<Pe>(thunk) {
                Ok(Import::Name(_, name)) => String::from_utf8_lossy(name).into_owned(),
                Ok(Import::Ordinal(ordinal)) => format!("{library}#{ordinal}"),
                Err(_) => break,
            };
            imports.push((slot, name));
            slot += slot_size;
        }
    }
    imports.sort_unstable();
    imports
}

/// The most exports read from one directory.
const MAX_EXPORTS: u32 = 1 << 16;

/// The named exports of an export directory at `rva`, read field by field: `NumberOfNames` at +24,
/// then the function, name and ordinal arrays at +28, +32 and +36.
fn exports_unaligned(
    data: &[u8],
    sections: &object::read::pe::SectionTable<'_>,
    base: u64,
    rva: u32,
) -> Vec<(u64, String)> {
    let at = |rva: u32| sections.pe_file_range_at(rva).and_then(|(offset, _)| data.get(offset as usize..));
    let word = |rva: u32| at(rva).and_then(|b| b.get(..4)).and_then(|b| b.try_into().ok()).map(u32::from_le_bytes);
    let half = |rva: u32| at(rva).and_then(|b| b.get(..2)).and_then(|b| b.try_into().ok()).map(u16::from_le_bytes);
    let (Some(names), Some(functions), Some(name_table), Some(ordinals)) = (
        word(rva.wrapping_add(24)),
        word(rva.wrapping_add(28)),
        word(rva.wrapping_add(32)),
        word(rva.wrapping_add(36)),
    ) else {
        return Vec::new();
    };
    (0..names.min(MAX_EXPORTS))
        .filter_map(|index| {
            let name_rva = word(name_table.checked_add(index * 4)?)?;
            let name: Vec<u8> = at(name_rva)?.iter().take(256).take_while(|&&b| b != 0).copied().collect();
            let ordinal = half(ordinals.checked_add(index * 2)?)?;
            let code = word(functions.checked_add(u32::from(ordinal) * 4)?)?;
            Some((base + u64::from(code), String::from_utf8_lossy(&name).into_owned()))
        })
        .collect()
}

/// Rounds of reading the leaf functions just found for the calls they make.
const LEAF_ROUNDS: usize = 8;

/// Functions without an unwind entry: the entry point, exports, relocated pointers to code and the
/// direct call targets in code already bounded that no `.pdata` range holds, each up to the next
/// function. Only code inside functions is decoded: a Delphi image keeps data in `.text`.
fn add_leaf_functions(image: &mut Image) {
    let code = image.metadata.code_ranges.clone();
    let mut candidates: Vec<u64> = image.metadata.entry.into_iter().collect();
    candidates.extend(image.symbols.iter().map(|(at, _)| *at));
    candidates.extend(image.pointers.iter().map(|(_, target)| *target));
    let mut leaves = std::collections::BTreeSet::new();
    let mut decode = image.functions.clone();
    for _ in 0..LEAF_ROUNDS {
        for function in &decode {
            candidates.extend(call_targets(image, function));
            // Starting with v0.13.1 a jump through an IAT slot ends a 32-bit function (#374).
            if image.metadata.i386 {
                candidates.extend(thunks::starts_after(image, function));
            }
        }
        let new: Vec<u64> = std::mem::take(&mut candidates)
            .into_iter()
            .filter(|&at| code.iter().any(|range| range.contains(&at)) && image.function_at(at).is_none())
            .filter(|at| leaves.insert(*at))
            .collect();
        if new.is_empty() {
            break;
        }
        decode = leaf_ranges(&image.functions, &leaves, &code, &new);
    }
    if leaves.is_empty() {
        return;
    }
    let starts: Vec<u64> = leaves.iter().copied().collect();
    let ranges = leaf_ranges(&image.functions, &leaves, &code, &starts);
    if image.metadata.i386 {
        thunks::name_thunks(image, &ranges);
    }
    image.functions.extend(ranges);
    image.metadata.function_starts = starts;
    image.functions.sort_by_key(|range| (range.start, range.end));
    image.functions.dedup();
    image.metadata.warn("function_ends_at_next_function_start");
}

/// The range of each of `starts`: up to the next start of a function or leaf, within its section.
fn leaf_ranges(
    functions: &[Range<u64>],
    leaves: &std::collections::BTreeSet<u64>,
    code: &[Range<u64>],
    starts: &[u64],
) -> Vec<Range<u64>> {
    starts
        .iter()
        .filter_map(|&start| {
            let section_end = code.iter().find(|range| range.contains(&start))?.end;
            let next_function = functions.get(functions.partition_point(|f| f.start <= start)).map(|f| f.start);
            let next_leaf = leaves.range(start + 1..).next().copied();
            let end = [next_function, next_leaf].into_iter().flatten().fold(section_end, u64::min);
            let end = end.min(start + MAX_SPAN);
            (start < end).then_some(start..end)
        })
        .collect()
}

/// The direct call targets in `function`.
fn call_targets(image: &Image, function: &Range<u64>) -> Vec<u64> {
    let mut targets = Vec::new();
    if let Some(bytes) = image.code(function) {
        crate::scan::decode_bits(image.metadata.bitness(), bytes, function.start, |instruction| {
            // A 32-bit image has no `.pdata` at all: a jump leaving the function is a tail call.
            let leaves = image.metadata.i386
                && instruction.flow_control() == iced_x86::FlowControl::UnconditionalBranch
                && crate::scan::branch_target(instruction).is_some_and(|target| !function.contains(&target));
            if (instruction.flow_control() == iced_x86::FlowControl::Call || leaves)
                && let Some(target) = crate::scan::branch_target(instruction)
            {
                targets.push(target);
            }
        });
    }
    targets
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]
    use super::is_pe;

    #[test]
    fn a_pe_image_is_told_by_its_signature() {
        let mut data = vec![0_u8; 0x100];
        data[..2].copy_from_slice(b"MZ");
        data[0x3c..0x40].copy_from_slice(&0x80_u32.to_le_bytes());
        data[0x80..0x84].copy_from_slice(b"PE\0\0");
        assert!(is_pe(&data));
        data[0x80] = b'X';
        assert!(!is_pe(&data));
        assert!(!is_pe(b"\x7fELF"));
    }

    #[test]
    fn a_truncated_pe32_is_read_as_pe32_and_refused_as_invalid() {
        let mut data = vec![0_u8; 0x100];
        data[..2].copy_from_slice(b"MZ");
        data[0x3c..0x40].copy_from_slice(&0x80_u32.to_le_bytes());
        data[0x80..0x84].copy_from_slice(b"PE\0\0");
        data[0x98..0x9a].copy_from_slice(&0x10b_u16.to_le_bytes());
        let error = super::image(data).err().expect("a truncated PE32 image is refused");
        let error = error.downcast_ref::<crate::image_format::InputError>().expect("an input error");
        assert!(!error.unsupported, "{}", error.message);
    }
}
