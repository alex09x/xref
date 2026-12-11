/*
 * XRef — .NET assemblies: ECMA-335 metadata, IL and portable PDBs (#343)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A .NET assembly keeps its code as IL with ECMA-335 metadata, so none of the native analyses
//! apply to it. xref reads the metadata into types, methods and fields, takes each method body as a
//! function named `Type::Method` at the address of its header, and answers `stats`, `sym`, `func`,
//! `classes`, `refs`, `callers`, `calls`, `asm` and `c` from the IL. A portable PDB next to the
//! assembly adds source lines and local names.

pub mod assembly;
pub mod bundle;
pub mod cli;
mod deobf;
mod enums;
mod generated;
mod heaps;
pub mod il;
mod layout;
mod lift;
mod listing;
mod metadata;
mod opcodes;
pub mod pdb;
pub mod r2r;
mod r2r_instances;
mod signature;
mod tables;
mod xrefs;

use std::error::Error;
use std::path::Path;

pub use assembly::Assembly;
pub use layout::is_managed;

use crate::image::{Image, Segment};
use crate::image_format::{InputError, Kind, Metadata};

/// The image of the .NET assembly in `data`: its sections as segments, each method body as a
/// function named `Type::Method`.
pub fn image(data: Vec<u8>) -> Result<Image, Box<dyn Error>> {
    let assembly =
        Assembly::parse(&data).ok_or_else(|| InputError::invalid("a .NET assembly whose metadata does not read"))?;
    // ReadyToRun x86-64 code reads as native code, named by the methods it was compiled from.
    if assembly.r2r.as_ref().is_some_and(|r2r| r2r.machine == r2r::Machine::X64) {
        let mut image = crate::pe::native_image(data)?;
        let taken: std::collections::HashSet<u64> = image.symbols.iter().map(|(at, _)| *at).collect();
        let names: Vec<(u64, String)> =
            assembly.native_names().into_iter().filter(|(at, _)| !taken.contains(at)).collect();
        image.symbols.extend(names);
        image.symbols.sort();
        image.metadata.dotnet = Some(Box::new(assembly));
        return Ok(image);
    }
    let base = assembly.layout.base;
    let segments = assembly
        .layout
        .sections
        .iter()
        .filter(|section| section.raw_size > 0 && (section.offset as usize) < data.len())
        .map(|section| {
            // Raw data past the virtual size is file alignment padding.
            let raw =
                if section.virtual_size == 0 { section.raw_size } else { section.raw_size.min(section.virtual_size) };
            let size = (raw as usize).min(data.len() - section.offset as usize);
            Segment { va: base + u64::from(section.rva), offset: section.offset as usize, size }
        })
        .collect();
    let functions = assembly.bodies.iter().map(|(range, _)| range.clone()).collect();
    let entry = assembly.method(assembly.cli.entry_point).and_then(|method| method.body.as_ref()).map(|(va, _)| *va);
    let metadata = Metadata { kind: Kind::Pe, base, entry, dotnet: Some(Box::new(assembly)), ..Metadata::default() };
    let mut image = Image { data, segments, functions, metadata, ..Image::default() };
    // The members an obfuscator renamed take names generated from their roles, read once (#387).
    let names = image
        .metadata
        .dotnet
        .as_deref()
        .map(|assembly| deobf::rename::generate(&deobf::Analysis::new(&image, assembly)));
    if let (Some(names), Some(assembly)) = (names, image.metadata.dotnet.as_deref_mut()) {
        assembly.apply_generated(names);
    }
    if let Some(assembly) = image.metadata.dotnet.as_deref() {
        image.symbols = method_symbols(assembly);
    }
    Ok(image)
}

/// Each method body's address with the method's name, by address.
fn method_symbols(assembly: &Assembly) -> Vec<(u64, String)> {
    let mut symbols: Vec<(u64, String)> = assembly
        .bodies
        .iter()
        .map(|(range, row)| (range.start, assembly.method_name(assembly.methods[*row as usize - 1].token)))
        .collect();
    symbols.sort();
    symbols
}

/// The assemblies an `AssemblyResolve` handler of the assembly in `image` loads from its
/// resources, as members: each with the resource it came from and its bytes or why there are none
/// (#412). Empty for an image that is not an assembly or registers no handler.
pub fn embedded_members(image: &Image) -> Vec<crate::members::Member> {
    let Some(assembly) = assembly(image) else { return Vec::new() };
    let analysis = deobf::Analysis::new(image, assembly);
    deobf::embedded::recover(&analysis).map_or_else(Vec::new, |embedded| {
        embedded
            .members
            .into_iter()
            .map(|member| crate::members::Member {
                name: member.name,
                source: member.resource.map(crate::members::Source::Resource),
                bytes: member.bytes,
            })
            .collect()
    })
}

/// The assembly an image was read from, if it is one.
pub fn assembly(image: &Image) -> Option<&Assembly> {
    image.metadata.dotnet.as_deref()
}

/// Read the portable PDB next to the assembly at `path` (`Name.pdb`), when there is one that was
/// made for it. Its names are the real ones, so members renamed from their roles get theirs back.
pub fn attach_pdb(image: &mut Image, path: &Path) {
    if let Some(assembly) = image.metadata.dotnet.as_deref_mut() {
        assembly.location = Some(path.to_path_buf());
        let methods = assembly.md.tables.rows[tables::METHOD_DEF];
        let guid = layout::pdb_guid(&assembly.layout, &image.data);
        assembly.pdb = pdb::Pdb::load(&path.with_extension("pdb"), methods, guid);
        if assembly.pdb.is_some() && !assembly.renamed.is_empty() {
            assembly.restore_names();
            image.symbols = method_symbols(assembly);
        }
    }
}
