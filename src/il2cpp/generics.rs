/*
 * XRef — Unity IL2CPP: names for the generic instances the binary compiled (#350)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A generic method, or a method of a generic type, has code per instantiation. The metadata
//! registration's generic method table pairs each instantiation (a method spec: the method, the
//! type arguments of its class and its own) with an index into the code registration's generic
//! method pointers. The code registration is found through its array of code-gen modules: the
//! count of assemblies, then a pointer to an array whose entries point at the modules. The
//! generic method pointers are a count and a pointer shortly before.

// Counts and indexes in these structures are 32-bit.
#![allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]

use std::collections::HashSet;

use super::binary::{TypeInfo, pointer, type_at};
use super::metadata::Metadata;
use crate::image::Image;

/// How far before the module count the generic method pointers may sit.
const SEARCH: u64 = 0x100;

/// The address of the code registration's module count: a count of `modules.len()` followed by
/// a pointer to an array of pointers to the modules.
fn module_count(image: &Image, modules: &[u64], assemblies: usize) -> Option<u64> {
    let modules: HashSet<u64> = modules.iter().copied().collect();
    let entries: HashSet<u64> =
        image.pointers.iter().filter(|(_, target)| modules.contains(target)).map(|(place, _)| *place).collect();
    image.pointers.iter().find_map(|&(place, target)| {
        {
            // Every assembly has a module; the ones without methods were not looked for.
            let count = image.read_u64(place.checked_sub(8)?)?;
            (entries.contains(&target) && (modules.len() as u64..=assemblies as u64).contains(&count))
                .then(|| place - 8)
        }
    })
}

/// A primitive's C# name by its element type.
const fn primitive(kind: u8) -> Option<&'static str> {
    Some(match kind {
        0x01 => "void",
        0x02 => "bool",
        0x03 => "char",
        0x04 => "sbyte",
        0x05 => "byte",
        0x06 => "short",
        0x07 => "ushort",
        0x08 => "int",
        0x09 => "uint",
        0x0a => "long",
        0x0b => "ulong",
        0x0c => "float",
        0x0d => "double",
        0x0e => "string",
        0x18 => "nint",
        0x19 => "nuint",
        0x1c => "object",
        0x13 | 0x1e => "T",
        0x1d | 0x14 => "array",
        _ => return None,
    })
}

/// A type argument's name.
fn type_text(metadata: &Metadata, info: TypeInfo) -> String {
    info.definition.map_or_else(
        || primitive(info.kind).unwrap_or("?").to_owned(),
        |definition| strip_arity(&metadata.type_name(definition)).to_owned(),
    )
}

/// A generic type's name without its arity suffix (a backtick and a number).
fn strip_arity(name: &str) -> &str {
    name.split('`').next().unwrap_or(name)
}

/// The type arguments of the generic instance at index `index` of the registration's list.
fn arguments(image: &Image, metadata: &Metadata, insts: Option<u64>, index: i32) -> Option<Vec<String>> {
    let at = pointer(image, insts? + 8 * u64::try_from(index).ok()?)?;
    let count = image.read_u64(at)?.min(16);
    let argv = pointer(image, at + 8)?;
    (0..count).map(|i| Some(type_text(metadata, type_at(image, metadata, pointer(image, argv + 8 * i)?)))).collect()
}

/// `(address, name)` of every generic instance whose code the binary holds, given the metadata
/// registration at `base` and the code-gen modules.
pub fn instances(image: &Image, metadata: &Metadata, base: u64, modules: &[u64]) -> Vec<(u64, String)> {
    let (Some(table_count), Some(table)) = (image.read_u64(base + 32), pointer(image, base + 40)) else {
        return Vec::new();
    };
    let (Some(spec_count), Some(specs)) = (image.read_u64(base + 64), pointer(image, base + 72)) else {
        return Vec::new();
    };
    let insts = pointer(image, base + 24);
    if table_count > 1 << 22 || spec_count > 1 << 22 {
        return Vec::new();
    }
    let width = if metadata.version >= 27 { 16 } else { 12 };
    let i32_at = |at: u64| image.read_u32(at).map(u32::cast_signed);
    // (method spec, index into the generic method pointers)
    let entries: Vec<(i32, i32)> = (0..table_count)
        .filter_map(|row| Some((i32_at(table + width * row)?, i32_at(table + width * row + 4)?)))
        .collect();
    let Some(largest) = entries.iter().map(|(_, index)| *index).max().and_then(|index| u64::try_from(index).ok())
    else {
        return Vec::new();
    };
    let Some(count_at) = module_count(image, modules, metadata.images.len()) else { return Vec::new() };
    // The generic method pointers: a count at least the largest index used, and an array whose
    // entries are functions.
    let pointers = (1..=SEARCH / 8).find_map(|step| {
        let at = count_at.checked_sub(8 * step)?;
        let count = image.read_u64(at)?;
        let array = pointer(image, at + 8)?;
        let sample =
            entries.iter().take(32).filter_map(|(_, index)| pointer(image, array + 8 * u64::try_from(*index).ok()?));
        let functions = sample.filter(|&code| image.function_at(code).is_some()).count();
        (count > largest && count <= 2 * largest + 16 && functions >= entries.len().min(32) / 2).then_some(array)
    });
    let Some(array) = pointers else { return Vec::new() };
    entries
        .iter()
        .filter_map(|&(spec, index)| {
            let code = pointer(image, array + 8 * u64::try_from(index).ok()?)?;
            image.function_at(code)?;
            let at = specs + 12 * u64::try_from(spec).ok().filter(|&spec| spec < spec_count)?;
            let method = usize::try_from(i32_at(at)?).ok().filter(|&method| method < metadata.methods.len())?;
            let class_args = arguments(image, metadata, insts, i32_at(at + 4)?);
            let method_args = arguments(image, metadata, insts, i32_at(at + 8)?);
            let definition = &metadata.methods[method];
            let owner = metadata.type_name(definition.declaring);
            let owner = match class_args {
                Some(args) => format!("{}<{}>", strip_arity(&owner), args.join(", ")),
                None => owner,
            };
            let method_args = method_args.map_or_else(String::new, |args| format!("<{}>", args.join(", ")));
            Some((code, format!("{owner}::{}{method_args}", definition.name)))
        })
        .collect()
}
