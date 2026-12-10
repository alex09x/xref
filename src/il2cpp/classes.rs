/*
 * XRef — Unity IL2CPP types as the classes the pseudo-C names fields by (#350)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! The pseudo-C names an object's fields (`arg_0->speed`, `arg_0->target->speed`) from a set of
//! classes that Free Pascal and Delphi RTTI give. An IL2CPP game gives the same: each type's
//! instance fields with their offsets, the class a field holds, and the parent whose fields come
//! first. A class is keyed by its type definition's index with a high bit set, so that no address
//! in code reads as one.

use super::Il2Cpp;
use super::binary::VALUETYPE;
use crate::pascal::{Class, Classes, Field};

/// The bit that makes a type definition index a class key.
pub const KEY: u64 = 0x4000_0000_0000_0000;

/// `FIELD_ATTRIBUTE_STATIC`.
const STATIC: u16 = 0x10;
/// `TYPE_ATTRIBUTE_INTERFACE`.
const INTERFACE: u32 = 0x20;

/// The classes of an IL2CPP game: every type that is not an interface, with its instance fields.
pub fn build(il2cpp: &Il2Cpp) -> Classes {
    let metadata = &il2cpp.metadata;
    let info = |type_index: i32| il2cpp.types.get(usize::try_from(type_index).ok()?).copied();
    let classes = metadata
        .types
        .iter()
        .enumerate()
        .filter(|(_, ty)| ty.flags & INTERFACE == 0)
        .map(|(index, ty)| {
            // A struct's fields are counted from its boxed form, behind the object header; its
            // methods get the bare struct.
            let header = if info(ty.byval).is_some_and(|byval| byval.kind == VALUETYPE) { 0x10 } else { 0 };
            let offsets = il2cpp.offsets.as_ref().and_then(|offsets| offsets.get(index));
            let fields = ty
                .fields
                .clone()
                .enumerate()
                .filter_map(|(position, field)| {
                    let definition = metadata.fields.get(field)?;
                    let kind = info(definition.type_index)?;
                    if kind.attrs & STATIC != 0 {
                        return None;
                    }
                    let offset = u64::try_from(offsets?.get(position)? - header).ok()?;
                    let class = kind.definition.filter(|_| kind.kind != VALUETYPE).map(|d| KEY | d as u64);
                    Some(Field { name: definition.name.clone(), offset, type_info: None, class })
                })
                .collect();
            Class {
                vmt: KEY | index as u64,
                name: metadata.type_name(index),
                instance_size: 0,
                parent: info(ty.parent).and_then(|parent| parent.definition).map(|parent| KEY | parent as u64),
                unit: None,
                type_info: 0,
                properties: Vec::new(),
                fields,
                methods: Vec::new(),
                published: Vec::new(),
            }
        })
        .collect();
    Classes::from_classes(classes)
}
