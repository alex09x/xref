/*
 * XRef Code — evidence-producing binary analysis
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */
use crate::image::Segment;
use object::{Architecture, BinaryFormat, Object, ObjectSegment, ObjectSymbol, SegmentFlags};
use std::{collections::BTreeSet, error::Error, fmt, ops::Range};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoadSegment {
    pub va: u64,
    pub file_offset: u64,
    pub file_size: u64,
    pub mem_size: u64,
    pub executable: bool,
    pub writable: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Elf,
    MachO,
    /// PE32+ (`crate::pe`).
    Pe,
}
/// The Pascal compiler that built an image.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pascal {
    /// Not built by a Pascal compiler xref recognizes.
    #[default]
    None,
    /// Free Pascal: the image has `.fpcdata` or `fpc.resources`.
    Fpc,
    /// Delphi or C++Builder for Win64: a PE32+ image with `.didata`.
    Delphi,
}

#[derive(Default)]
pub struct Metadata {
    pub kind: Kind,
    pub base: u64,
    pub entry: Option<u64>,
    pub function_starts: Vec<u64>,
    pub code_ranges: Vec<Range<u64>>,
    pub search_excluded: Vec<Range<u64>>,
    pub exports: BTreeSet<u64>,
    pub uncovered_starts: usize,
    pub warnings: Vec<&'static str>,
    pub load_segments: Vec<LoadSegment>,
    pub build_id: Option<Vec<u8>>,
    /// Code for arm64: decoded by `crate::arm64`, never by the x86-64 decoder.
    pub arm64: bool,
    /// 32-bit x86 code (a PE32 or ELF32 i386 image): decoded in 32-bit mode, 4-byte pointers (#349).
    pub i386: bool,
    /// Where a 32-bit ELF file has its global offset table.
    pub got: Option<crate::i386::got::Got>,
    /// Set when the function names came from DWARF, the binary having no `.symtab` names.
    pub debug_info: Option<crate::debug_info::Summary>,
    /// The compressed debug sections reading the names expanded, for later line table reads.
    pub expanded_debug: crate::debug_info::Expanded,
    /// The function ranges came from `.debug_frame`: the binary has no `.eh_frame`.
    pub debug_frame: bool,
    /// Sorted starts of the functions only a DWARF subprogram bounds (no unwind entry covers them).
    pub subprogram_ranges: Vec<u64>,
    /// The whole line table, read once for commands that place many functions (`c`, `dump`).
    pub line_table: std::sync::OnceLock<Option<crate::debug_lines::LineTable>>,
    /// The global variables DWARF and the symtab section name, read once (`crate::globals`).
    pub globals: std::sync::OnceLock<Vec<crate::globals::Global>>,
    /// How many `pointers` were found by scanning data: a position-dependent executable has no
    /// relocations to give them.
    pub scanned_pointers: usize,
    /// The thunks found between the functions that move `self` for a method called through an
    /// interface.
    pub adjusting_thunks: usize,
    /// How many function names came from Free Pascal RTTI: the binary has no `.symtab` or DWARF names.
    pub rtti_names: usize,
    /// How many Delphi System helpers were named by the shape of their code (`System.@AsClass`).
    pub rtl_names: usize,
    /// How many function names were read from Free Pascal `.symtab` symbols (`TITEMS.ITEMBYNAME`).
    pub fpc_symbols: usize,
    /// Which Pascal compiler built it, if one did.
    pub pascal: Pascal,
    /// The .NET assembly the image holds: its metadata and IL (`crate::dotnet`).
    pub dotnet: Option<Box<crate::dotnet::Assembly>>,
    /// Its classes, scanned once (`crate::pascal::classes`).
    pub pascal_classes: std::sync::OnceLock<crate::pascal::Classes>,
    /// The xmm registers a call to a function may change, by its start, once asked
    /// (`crate::xmm_live::call_clobbers`).
    pub xmm_clobbers: std::sync::Mutex<std::collections::HashMap<u64, u16>>,
    /// What each function leaves on the x87 stack, by its start, once asked (`crate::fpu`).
    pub x87_leaves: std::sync::Mutex<std::collections::HashMap<u64, crate::fpu::Leaves>>,
    /// The general registers that a call of each function can change.
    pub gpr_changes: std::sync::Mutex<std::collections::HashMap<u64, u16>>,
    /// The signatures read from the code of the functions, once asked (`crate::sig::fn_sig`).
    pub signatures: crate::sig::Cache,
    /// Those of arm64 functions, by the address and how many calls deep each was reached.
    pub arm64_signatures: crate::arm64::SignatureCache,
    /// How many bits of its result a function sets (`crate::result_bits`), and how many bytes of an argument
    /// it reads (`crate::passed_bytes`), once asked.
    pub result_bits: std::sync::Mutex<std::collections::HashMap<u64, Option<u8>>>,
    pub passed_bytes: std::sync::Mutex<std::collections::HashMap<(u64, iced_x86::Register), u8>>,
    /// What a Unity IL2CPP game's `global-metadata.dat` adds (`crate::il2cpp`).
    pub il2cpp: Option<Box<crate::il2cpp::Il2Cpp>>,
    /// The slices of a universal Mach-O this image was read from, and which one.
    pub universal: Option<crate::macho::fat::Universal>,
}
impl Metadata {
    pub const fn format(&self) -> &'static str {
        match self.kind {
            Kind::Elf => "elf",
            Kind::MachO => "macho",
            Kind::Pe => "pe",
        }
    }
    pub const fn rva_basis(&self) -> &'static str {
        match self.kind {
            Kind::Elf => "lowest_load_segment_va",
            Kind::MachO => "macho_text_segment_vmaddr",
            Kind::Pe => "pe_image_base",
        }
    }
    /// The bitness its x86 code is decoded in.
    pub const fn bitness(&self) -> u32 {
        if self.i386 { 32 } else { 64 }
    }
    /// The size of a pointer its data holds.
    pub const fn pointer_size(&self) -> usize {
        if self.i386 { 4 } else { 8 }
    }
    pub fn warn(&mut self, value: &'static str) {
        if !self.warnings.contains(&value) {
            self.warnings.push(value);
        }
    }
}
#[derive(Debug)]
pub struct InputError {
    pub unsupported: bool,
    pub message: String,
}
impl InputError {
    pub fn unsupported(message: impl Into<String>) -> Self {
        Self { unsupported: true, message: message.into() }
    }
    pub fn invalid(message: impl Into<String>) -> Self {
        Self { unsupported: false, message: message.into() }
    }
}
impl fmt::Display for InputError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.message.fmt(f)
    }
}
impl Error for InputError {}

/// The inputs xref reads, as an error names them.
const SUPPORTED: &str = "supported input: little-endian x86-64, i386 or aarch64 ELF, 64-bit x86-64 or arm64 Mach-O (thin or universal), or PE32+ x86-64 or PE32 i386";

pub fn parse(data: &[u8]) -> Result<object::File<'_>, InputError> {
    let magic = data.get(..4).unwrap_or_default();
    let supported_magic = magic == b"\x7fELF" || magic == [0xcf, 0xfa, 0xed, 0xfe];
    let file = object::File::parse(data).map_err(|e| {
        if supported_magic { InputError::invalid(e.to_string()) } else { InputError::unsupported(SUPPORTED) }
    })?;
    // An arm64 Mach-O is read by `crate::macho::arm64::code_image`, from its function starts.
    // An ELF32 i386 image is read for navigation (#349).
    let i386 = file.format() == BinaryFormat::Elf && file.architecture() == Architecture::I386 && !file.is_64();
    let architecture = match file.format() {
        BinaryFormat::Elf => matches!(file.architecture(), Architecture::X86_64 | Architecture::Aarch64),
        BinaryFormat::MachO => file.architecture() == Architecture::X86_64,
        _ => false,
    };
    if !((architecture && file.is_64()) || i386) || !file.is_little_endian() {
        return Err(InputError::unsupported(format!("{SUPPORTED}; 32-bit inputs are unsupported")));
    }
    if file.format() == BinaryFormat::MachO {
        crate::macho::profile::validate(data)?;
    }
    Ok(file)
}
pub fn collect_load_segments(file: &object::File<'_>) -> Result<Vec<LoadSegment>, InputError> {
    let mut out = Vec::new();
    for segment in file.segments() {
        let mem_size = segment.size();
        if mem_size == 0 {
            continue;
        }
        if file.format() == BinaryFormat::MachO && segment.name().ok() == Some(Some("__PAGEZERO")) {
            continue;
        }
        let (file_offset, file_size) = segment.file_range();
        if segment.address().checked_add(mem_size).is_none() || file_offset.checked_add(file_size).is_none() {
            return Err(InputError::invalid("segment range overflow"));
        }
        let (executable, writable) = match segment.flags() {
            SegmentFlags::Elf { p_flags } => (p_flags & object::elf::PF_X != 0, p_flags & object::elf::PF_W != 0),
            SegmentFlags::MachO { initprot, .. } => (initprot & 0x04 != 0, initprot & 0x02 != 0),
            _ => (false, false),
        };
        out.push(LoadSegment { va: segment.address(), file_offset, file_size, mem_size, executable, writable });
    }
    out.sort_by_key(|s| (s.va, s.file_offset));
    Ok(out)
}

pub fn metadata(
    file: &object::File<'_>,
    data: &[u8],
    segments: &[Segment],
    functions: &[Range<u64>],
) -> Result<Metadata, Box<dyn Error>> {
    if file.format() == BinaryFormat::MachO {
        return crate::macho::profile::metadata(file, data, segments, functions).map_err(Into::into);
    }
    let load_segments = collect_load_segments(file)?;
    let base = load_segments.iter().map(|s| s.va).min().or_else(|| segments.iter().map(|s| s.va).min()).unwrap_or(0);
    let code_ranges =
        load_segments.iter().filter(|s| s.executable && s.mem_size > 0).map(|s| s.va..s.va + s.mem_size).collect();
    // A malformed note costs the build ID only, not the whole binary.
    let build_id = file.build_id().ok().flatten().map(<[u8]>::to_vec);
    let mut out = Metadata { base, code_ranges, load_segments, build_id, ..Metadata::default() };
    if file.entry() != 0 {
        out.entry = Some(file.entry());
        out.exports.insert(file.entry());
    }
    for symbol in file.dynamic_symbols() {
        if symbol.is_definition() && symbol.address() != 0 {
            out.exports.insert(symbol.address());
        }
    }
    Ok(out)
}
