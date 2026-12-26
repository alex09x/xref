/*
 * XRef — global variables by address: DWARF variables and ELF symtab section objects (#409)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A `DW_TAG_variable` whose location is one `DW_OP_addr` names a global, with the size and name
//! of its type; an `STT_OBJECT` symbol names one in a binary whose DWARF does not. Both are read
//! once, on the first command that asks (`c`, `sym --data`), and kept with the image.

use std::collections::BTreeMap;

use gimli::{AttributeValue, DebuggingInformationEntry, Unit, UnitOffset};
use object::{Object, ObjectSymbol};

use crate::debug_info::Dwarf;
use crate::image::Image;
use crate::image_format::Kind;

type Reader<'a> = gimli::EndianSlice<'a, gimli::LittleEndian>;

/// A named field of a structure, at its offset.
#[derive(Clone, Debug)]
pub struct Member {
    pub offset: u64,
    pub name: String,
    /// Bytes of the member's type, when its DWARF says.
    pub size: Option<u64>,
}

/// A global variable: where it is, its name, and what its DWARF type says.
#[derive(Clone, Debug)]
pub struct Global {
    pub addr: u64,
    pub name: String,
    pub size: Option<u64>,
    pub type_name: Option<String>,
    /// The members of a structure type, by offset.
    pub members: Vec<Member>,
}

impl Global {
    /// Whether `addr` falls inside the variable: its first byte without a size.
    pub fn contains(&self, addr: u64) -> bool {
        self.size
            .filter(|size| *size > 0)
            .map_or(addr == self.addr, |size| addr >= self.addr && addr - self.addr < size)
    }

    /// How the byte at `addr` inside it reads: `Name`, `Name.Member` or `Name + 0x4`.
    pub fn describe(&self, addr: u64) -> String {
        let offset = addr - self.addr;
        if offset == 0 && self.members.first().is_none_or(|member| member.offset != 0) {
            return self.name.clone();
        }
        self.members
            .iter()
            .find(|member| member.offset == offset)
            .map_or_else(|| format!("{} + {offset:#x}", self.name), |member| format!("{}.{}", self.name, member.name))
    }

    /// Bytes of what [`Global::describe`] names at `addr`: the variable or its member, when known.
    pub fn width(&self, addr: u64) -> Option<u64> {
        let offset = addr - self.addr;
        self.members
            .iter()
            .find(|member| member.offset == offset)
            .map_or_else(|| self.size.filter(|_| offset == 0), |member| member.size)
    }
}

/// The global variables of `image`, sorted by address, read on the first call.
pub fn globals(image: &Image) -> &[Global] {
    image.metadata.globals.get_or_init(|| read(image))
}

/// The variable holding `addr`.
pub fn containing(image: &Image, addr: u64) -> Option<&Global> {
    let all = globals(image);
    let after = all.partition_point(|global| global.addr <= addr);
    all[..after].iter().rev().take(8).find(|global| global.contains(addr))
}

fn read(image: &Image) -> Vec<Global> {
    let mut by_addr: BTreeMap<u64, Global> = BTreeMap::new();
    if image.metadata.kind == Kind::Elf
        && let Ok(file) = object::File::parse(image.data.as_slice())
    {
        for global in symtab_objects(&file) {
            by_addr.insert(global.addr, global);
        }
        // DWARF names the same address better: its own name, a size and a type.
        for global in dwarf_variables(image, &file) {
            by_addr.insert(global.addr, global);
        }
    }
    // The global records of a Pascal program, by their RTTI (#450).
    crate::pascal::record_globals::add(image, &mut by_addr);
    by_addr.into_values().collect()
}

/// The `STT_OBJECT` symbols of the symtab section.
fn symtab_objects(file: &object::File<'_>) -> Vec<Global> {
    file.symbols()
        .filter(|symbol| symbol.kind() == object::SymbolKind::Data && symbol.section_index().is_some())
        .filter(|symbol| symbol.address() != 0)
        .filter_map(|symbol| {
            let raw = symbol.name().ok().filter(|name| !name.is_empty())?;
            // A Free Pascal unit variable reads as its name (`U_$P$STOCK_$$_VERBOSE` is VERBOSE); a
            // C++ name reads demangled; a name that is no identifier (`.L__unnamed_1`, a mangled
            // Rust static, `completed.0`) names nothing in pseudo-C.
            let name =
                crate::names::c_ident(&crate::pascal::symtab::demangle(raw).unwrap_or_else(|| raw.to_owned()), false)?;
            Some(Global {
                addr: symbol.address(),
                name,
                size: Some(symbol.size()).filter(|size| *size > 0),
                type_name: None,
                members: Vec::new(),
            })
        })
        .collect()
}

/// Every `DW_TAG_variable` at a fixed address.
fn dwarf_variables(image: &Image, file: &object::File<'_>) -> Vec<Global> {
    if file.section_by_name(".debug_info").is_none() {
        return Vec::new();
    }
    let Ok(sections) = crate::debug_info::sections(file, Some(&image.metadata.expanded_debug)) else {
        return Vec::new();
    };
    let dwarf = crate::debug_info::dwarf(&sections);
    let mut found = Vec::new();
    let mut headers = dwarf.units();
    while let Ok(Some(header)) = headers.next() {
        let Ok(unit) = dwarf.unit(header) else { continue };
        let _ = unit_variables(&dwarf, &unit, &mut found);
    }
    found
}

fn unit_variables(dwarf: &Dwarf<'_>, unit: &Unit<Reader<'_>>, found: &mut Vec<Global>) -> gimli::Result<()> {
    let mut entries = unit.entries();
    while let Some((_, entry)) = entries.next_dfs()? {
        if entry.tag() != gimli::DW_TAG_variable {
            continue;
        }
        let Some(addr) = fixed_address(unit, entry) else { continue };
        let Some(name) = crate::debug_info::text(dwarf, unit, entry, gimli::DW_AT_name) else { continue };
        let mut global = Global { addr, name, size: None, type_name: None, members: Vec::new() };
        if let Some(offset) = type_ref(unit, entry) {
            describe_type(dwarf, unit, offset, &mut global);
        }
        found.push(global);
    }
    Ok(())
}

/// The address of a location that is one `DW_OP_addr`.
fn fixed_address(unit: &Unit<Reader<'_>>, entry: &DebuggingInformationEntry<'_, '_, Reader<'_>>) -> Option<u64> {
    let Ok(Some(AttributeValue::Exprloc(expression))) = entry.attr_value(gimli::DW_AT_location) else { return None };
    let bytes = expression.0.slice();
    let size = usize::from(unit.encoding().address_size);
    let (&op, operand) = bytes.split_first()?;
    if op != gimli::DW_OP_addr.0 || operand.len() != size {
        return None;
    }
    let mut value = [0_u8; 8];
    value.get_mut(..size)?.copy_from_slice(operand);
    Some(u64::from_le_bytes(value)).filter(|addr| *addr != 0)
}

/// The type of `entry` in its unit: Free Pascal refers to it by `.debug_info` offset (`DW_FORM_ref_addr`).
fn type_ref(unit: &Unit<Reader<'_>>, entry: &DebuggingInformationEntry<'_, '_, Reader<'_>>) -> Option<UnitOffset> {
    match entry.attr_value(gimli::DW_AT_type) {
        Ok(Some(AttributeValue::UnitRef(offset))) => Some(offset),
        Ok(Some(AttributeValue::DebugInfoRef(offset))) => offset.to_unit_offset(&unit.header),
        _ => None,
    }
}

/// The type name (the first one along typedefs and qualifiers), its size and a structure's members.
fn describe_type(dwarf: &Dwarf<'_>, unit: &Unit<Reader<'_>>, mut offset: UnitOffset, global: &mut Global) {
    for _ in 0..16 {
        let Ok(entry) = unit.entry(offset) else { return };
        if global.type_name.is_none() {
            global.type_name = crate::debug_info::text(dwarf, unit, &entry, gimli::DW_AT_name);
        }
        let tag = entry.tag();
        if global.size.is_none() {
            global.size = match entry.attr_value(gimli::DW_AT_byte_size) {
                Ok(Some(value)) => value.udata_value(),
                _ if matches!(tag, gimli::DW_TAG_pointer_type | gimli::DW_TAG_reference_type) => {
                    Some(u64::from(unit.encoding().address_size))
                }
                _ => None,
            };
        }
        if matches!(tag, gimli::DW_TAG_structure_type | gimli::DW_TAG_union_type) {
            global.members = members(dwarf, unit, offset).unwrap_or_default();
            return;
        }
        if !matches!(tag, gimli::DW_TAG_typedef | gimli::DW_TAG_const_type | gimli::DW_TAG_volatile_type) {
            return;
        }
        let Some(next) = type_ref(unit, &entry) else { return };
        offset = next;
    }
}

fn members(dwarf: &Dwarf<'_>, unit: &Unit<Reader<'_>>, offset: UnitOffset) -> gimli::Result<Vec<Member>> {
    let mut tree = unit.entries_tree(Some(offset))?;
    let root = tree.root()?;
    let mut children = root.children();
    let mut found = Vec::new();
    while let Some(child) = children.next()? {
        let entry = child.entry();
        if entry.tag() != gimli::DW_TAG_member {
            continue;
        }
        let Some(name) = crate::debug_info::text(dwarf, unit, entry, gimli::DW_AT_name) else { continue };
        let offset = match entry.attr_value(gimli::DW_AT_data_member_location)? {
            // Free Pascal writes `DW_OP_plus_uconst N`.
            Some(AttributeValue::Exprloc(expression)) => match expression.0.slice().split_first() {
                Some((&op, rest)) if op == gimli::DW_OP_plus_uconst.0 => {
                    gimli::Reader::read_uleb128(&mut gimli::EndianSlice::new(rest, gimli::LittleEndian)).ok()
                }
                _ => None,
            },
            Some(value) => value.udata_value(),
            None => None,
        };
        if let Some(offset) = offset {
            let size = type_ref(unit, entry).and_then(|ty| type_size(unit, ty));
            found.push(Member { offset, name, size });
        }
    }
    found.sort_by_key(|member| member.offset);
    Ok(found)
}

/// Bytes of the type at `offset`, along typedefs and qualifiers; a pointer is an address.
fn type_size(unit: &Unit<Reader<'_>>, mut offset: UnitOffset) -> Option<u64> {
    for _ in 0..16 {
        let entry = unit.entry(offset).ok()?;
        if let Ok(Some(value)) = entry.attr_value(gimli::DW_AT_byte_size) {
            return value.udata_value();
        }
        if matches!(entry.tag(), gimli::DW_TAG_pointer_type | gimli::DW_TAG_reference_type) {
            return Some(u64::from(unit.encoding().address_size));
        }
        offset = type_ref(unit, &entry)?;
    }
    None
}
