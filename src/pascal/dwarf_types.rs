/*
 * XRef — class members and class results of Free Pascal functions from their DWARF (#408)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! The RTTI of a Free Pascal class names only its published fields; its DWARF names them all
//! (`DW_TAG_member` with `DW_AT_data_member_location`), says which hold an object of a class or a
//! dynamic array of objects (`FList: array of TItem`), and which function returns an object
//! (`DW_AT_type` of a `DW_TAG_subprogram`: a typedef of a pointer to a `DW_TAG_class_type`).

use std::collections::HashMap;

use gimli::{AttributeValue, Operation, UnitOffset};

use crate::image::Image;

/// A field the DWARF of a class names: the class an object it holds is of, or the class of the
/// elements of a dynamic array it holds, by name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Member {
    pub name: String,
    pub offset: u64,
    pub class: Option<String>,
    pub elements: Option<String>,
}

/// The members of each class and the class each function with code returns an object of, by name.
#[derive(Default, Debug)]
pub struct Types {
    pub members: HashMap<String, Vec<Member>>,
    pub results: HashMap<u64, String>,
}

/// The most type links followed from one type.
const MAX_LINKS: usize = 16;

/// One entry of a unit, as far as types need it.
struct Node {
    tag: gimli::DwTag,
    name: Option<String>,
    ty: Option<UnitOffset>,
    parent: Option<UnitOffset>,
    offset: Option<u64>,
    start: Option<u64>,
}

/// The class types and results the DWARF of `image` describes; empty without DWARF.
pub fn read(image: &Image) -> Types {
    let mut types = Types::default();
    let Ok(file) = object::File::parse(&*image.data) else { return types };
    let Ok(sections) = crate::debug_info::sections(&file, Some(&image.metadata.expanded_debug)) else {
        return types;
    };
    if !sections.contains_key(&gimli::SectionId::DebugInfo) {
        return types;
    }
    let dwarf = crate::debug_info::dwarf(&sections);
    let mut units = dwarf.units();
    while let Ok(Some(header)) = units.next() {
        if let Ok(unit) = dwarf.unit(header) {
            let _ = read_unit(&dwarf, &unit, &mut types);
        }
    }
    types
}

fn read_unit(
    dwarf: &crate::debug_info::Dwarf<'_>,
    unit: &gimli::Unit<gimli::EndianSlice<'_, gimli::LittleEndian>>,
    types: &mut Types,
) -> gimli::Result<()> {
    let mut nodes: HashMap<UnitOffset, Node> = HashMap::new();
    let mut parents: Vec<(isize, UnitOffset)> = Vec::new();
    let mut depth = 0_isize;
    let mut entries = unit.entries();
    while let Some((delta, entry)) = entries.next_dfs()? {
        depth += delta;
        while parents.last().is_some_and(|(at, _)| *at >= depth) {
            parents.pop();
        }
        let name = entry
            .attr_value(gimli::DW_AT_name)?
            .and_then(|value| dwarf.attr_string(unit, value).ok())
            .map(|text| text.to_string_lossy().into_owned());
        let ty = match entry.attr_value(gimli::DW_AT_type)? {
            Some(AttributeValue::UnitRef(at)) => Some(at),
            // Free Pascal refers to types with `DW_FORM_ref_addr`.
            Some(AttributeValue::DebugInfoRef(at)) => at.to_unit_offset(&unit.header),
            _ => None,
        };
        let offset = match entry.attr_value(gimli::DW_AT_data_member_location)? {
            Some(AttributeValue::Exprloc(expression)) => match expression.operations(unit.encoding()).next() {
                Ok(Some(Operation::PlusConstant { value })) => Some(value),
                _ => None,
            },
            Some(value) => value.udata_value(),
            None => None,
        };
        let start = match entry.attr_value(gimli::DW_AT_low_pc)? {
            Some(value) => dwarf.attr_address(unit, value)?.filter(|&at| at != 0),
            None => None,
        };
        let parent = parents.last().map(|(_, at)| *at);
        nodes.insert(entry.offset(), Node { tag: entry.tag(), name, ty, parent, offset, start });
        parents.push((depth, entry.offset()));
    }
    for node in nodes.values() {
        match node.tag {
            gimli::DW_TAG_member => {
                let (Some(name), Some(offset)) = (&node.name, node.offset) else { continue };
                let Some(owner) = node.parent.and_then(|at| nodes.get(&at)) else { continue };
                if !matches!(owner.tag, gimli::DW_TAG_class_type | gimli::DW_TAG_structure_type) {
                    continue;
                }
                let Some(owner) = &owner.name else { continue };
                let class = node.ty.and_then(|ty| class_at(&nodes, ty));
                let elements = node.ty.and_then(|ty| elements_at(&nodes, ty));
                types.members.entry(owner.clone()).or_default().push(Member {
                    name: name.clone(),
                    offset,
                    class,
                    elements,
                });
            }
            gimli::DW_TAG_subprogram => {
                let (Some(start), Some(ty)) = (node.start, node.ty) else { continue };
                if let Some(class) = class_at(&nodes, ty) {
                    types.results.insert(start, class);
                }
            }
            _ => {}
        }
    }
    Ok(())
}

impl super::Classes {
    /// The class named `name`, by VMT; Pascal names are case-insensitive.
    fn vmt_named(&self, name: &str) -> Option<u64> {
        self.by_name
            .get(name)
            .copied()
            .or_else(|| self.all.iter().find(|(_, class)| class.name.eq_ignore_ascii_case(name)).map(|(&vmt, _)| vmt))
    }

    /// The members and class results the DWARF gives the classes found.
    pub(super) fn add_dwarf(&mut self, types: &Types) {
        for (owner, members) in &types.members {
            let Some(vmt) = self.vmt_named(owner) else { continue };
            let fields = members
                .iter()
                .map(|member| {
                    let class = member.class.as_deref().and_then(|name| self.vmt_named(name));
                    let elements = member.elements.as_deref().and_then(|name| self.vmt_named(name));
                    let field =
                        super::Field { name: member.name.clone(), offset: member.offset, type_info: None, class };
                    (field, elements)
                })
                .collect();
            self.dwarf_fields.insert(vmt, fields);
        }
        self.results =
            types.results.iter().filter_map(|(&start, class)| Some((start, self.vmt_named(class)?))).collect();
    }

    /// The class each function with code returns an object of, by VMT, by the function's start.
    pub const fn results(&self) -> &HashMap<u64, u64> {
        &self.results
    }
}

/// The class `ty` points to (through typedefs and qualifiers, a pointer at least once).
fn class_at(nodes: &HashMap<UnitOffset, Node>, ty: UnitOffset) -> Option<String> {
    let mut at = ty;
    let mut pointer = false;
    for _ in 0..MAX_LINKS {
        let node = nodes.get(&at)?;
        match node.tag {
            gimli::DW_TAG_pointer_type => pointer = true,
            gimli::DW_TAG_typedef | gimli::DW_TAG_const_type | gimli::DW_TAG_volatile_type => {}
            gimli::DW_TAG_class_type | gimli::DW_TAG_structure_type => {
                return node.name.clone().filter(|_| pointer);
            }
            _ => return None,
        }
        at = node.ty?;
    }
    None
}

/// The class of the elements of the array `ty` is (through typedefs), when they point to objects.
fn elements_at(nodes: &HashMap<UnitOffset, Node>, ty: UnitOffset) -> Option<String> {
    let mut at = ty;
    for _ in 0..MAX_LINKS {
        let node = nodes.get(&at)?;
        match node.tag {
            gimli::DW_TAG_typedef | gimli::DW_TAG_const_type | gimli::DW_TAG_volatile_type => {}
            gimli::DW_TAG_array_type => return class_at(nodes, node.ty?),
            _ => return None,
        }
        at = node.ty?;
    }
    None
}
