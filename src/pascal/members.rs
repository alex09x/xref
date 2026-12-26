/*
 * xref — Ultra blazing fast cross-references of an x86-64 ELF binary
 * Copyright (c) 2026 Alexander Panasenko
 *
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! What names the offsets in an object: the fields and properties of its class and of the classes it
//! inherits from, with the bytes a value of each takes.

use std::collections::{BTreeMap, HashMap};

use super::{Class, Classes, rtti};
use crate::image::Image;

/// What names a field offset of a class: a field or a property, and what its value is: an object
/// of a class, a record held in place, or the address of a record (a typed pointer), each record by
/// the address of its RTTI.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Member<'a> {
    pub name: &'a str,
    pub class: Option<u64>,
    pub record: Option<u64>,
    pub points_to: Option<u64>,
    /// The class of the objects a dynamic array it holds points to, by VMT (from DWARF).
    pub elements: Option<u64>,
    /// Bytes of its value, when its type says.
    pub width: Option<u64>,
}

/// Bytes of a value of each type that the fields and properties of `classes` and `records` have.
pub(super) fn widths(
    image: &Image,
    classes: &BTreeMap<u64, Class>,
    records: &HashMap<u64, rtti::Record>,
) -> HashMap<u64, u64> {
    let of_classes = classes.values().flat_map(|class| {
        let fields = class.fields.iter().filter_map(|field| field.type_info);
        fields.chain(class.properties.iter().filter_map(|property| property.type_info))
    });
    let of_records = records.values().flat_map(|record| record.fields.iter().filter_map(|field| field.type_info));
    of_classes.chain(of_records).filter_map(|at| Some((at, rtti::width(image, at)?))).collect()
}

impl Classes {
    /// Bytes of a value of the type whose RTTI is at `type_info`.
    pub(super) fn width(&self, type_info: Option<u64>) -> Option<u64> {
        self.widths.get(&type_info?).copied()
    }

    /// What names each field offset of a class and its ancestors: the field the RTTI names, else
    /// a published property that reads or writes it. The class's own names win over an ancestor's.
    pub fn fields(&self, vmt: u64) -> BTreeMap<u64, Member<'_>> {
        let mut fields = BTreeMap::new();
        for class in self.lineage(vmt) {
            for field in &class.fields {
                let record = field.type_info.filter(|type_info| self.records.contains_key(type_info));
                let points_to = field.type_info.and_then(|type_info| self.pointee(type_info));
                fields.entry(field.offset).or_insert_with(|| Member {
                    name: field.name.as_str(),
                    class: field.class,
                    record,
                    points_to,
                    elements: None,
                    width: if field.class.is_some() { Some(8) } else { self.width(field.type_info) },
                });
            }
            for property in &class.properties {
                let class = property.type_info.and_then(|type_info| self.by_type_info(type_info));
                for offset in [property.read, property.write].into_iter().flatten() {
                    fields.entry(offset).or_insert_with(|| Member {
                        name: property.name.as_str(),
                        class,
                        record: None,
                        points_to: None,
                        elements: None,
                        width: self.width(property.type_info),
                    });
                }
            }
        }
        // The DWARF names what the RTTI does not (`FList`, a public `Price`), and its element types.
        for class in self.lineage(vmt) {
            for (field, elements) in self.dwarf_fields.get(&class.vmt).into_iter().flatten() {
                let member = fields.entry(field.offset).or_insert_with(|| Member {
                    name: field.name.as_str(),
                    class: field.class,
                    record: None,
                    points_to: None,
                    elements: None,
                    width: field.class.or(*elements).map(|_| 8),
                });
                member.elements = member.elements.or(*elements);
            }
        }
        fields
    }
}
