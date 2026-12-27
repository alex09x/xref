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
mod callers;
mod classes;
pub mod cli;
mod deobf;
mod enums;
mod foreign;
mod generated;
mod heaps;
pub mod il;
mod layout;
mod lift;
mod listing;
mod metadata;
mod names;
mod opcodes;
mod open;
pub mod pdb;
pub mod r2r;
mod r2r_instances;
mod signature;
mod slots;
pub mod stubs;
mod tables;
mod xrefs;

use std::error::Error;
use std::path::Path;

pub use assembly::Assembly;
pub use layout::is_managed;

use crate::image::{Image, Segment};
use crate::image_format::{InputError, Kind, Metadata};
use crate::recovered_cache::{FileDigest, Kept};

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
    // Bodies a module initializer writes into the loaded image read as written (#413).
    let (data, assembly) = restore_bodies(data, assembly);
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

/// The file with the method bodies its module initializer writes into the image, and the assembly
/// read from it with its stubs: the bodies still stubs, and why (#413). The initializer runs only
/// when the file has stubs and its code asks for the module's image base.
fn restore_bodies(data: Vec<u8>, assembly: Assembly) -> (Vec<u8>, Assembly) {
    let found = stubs::detect(&assembly, &data);
    let methods = assembly.bodies.len();
    // `return true;` alone says nothing; the table of a hook names its methods (#461).
    if found.is_empty() && (stubs::only_true(&assembly, &data).is_empty() || !stubs::writes_image(&assembly)) {
        return (data, assembly);
    }
    let report = stubs::BodyStubs { before: found.len(), methods, ..stubs::BodyStubs::default() };
    let unrestored =
        "the real body is written at run time, and no module initializer writing it into the image was found";
    if !stubs::writes_image(&assembly) {
        if !stubs::significant(found.len(), methods) {
            return (data, assembly);
        }
        return finish(data, assembly, report, &found, unrestored);
    }
    let digest = crate::recovered_cache::digest(&data);
    let kept = Kept::of(&digest);
    let image = Image { data, ..Image::default() };
    // What the initializer wrote for an earlier command is not computed again (#439).
    let restored = kept.as_ref().and_then(deobf::bodies::Restored::kept).or_else(|| {
        let _notice = crate::notice::Notice::after_a_second(format!(
            "running the module initializer of {} in the IL evaluator to decrypt its method bodies",
            assembly.name
        ));
        let restored = deobf::bodies::restore(&deobf::Analysis::new(&image, &assembly))?;
        if let Some(kept) = &kept {
            restored.keep(kept);
        }
        Some(restored)
    });
    let data = image.data;
    let Some(restored) = restored else { return finish(data, assembly, report, &found, unrestored) };
    let (data, assembly) = restored
        .data
        .and_then(|patched| Assembly::parse(&patched).map(|reparsed| (patched, reparsed)))
        .unwrap_or((data, assembly));
    let reason = if restored.finished {
        format!("{} returned without writing this body", restored.initializer)
    } else {
        format!("{} stopped before writing this body: {}", restored.initializer, restored.stopped)
    };
    let mut left = stubs::detect(&assembly, &data);
    let count = found.keys().filter(|row| !left.contains_key(row)).count();
    // A JIT hook's table gives the code of stubs the image keeps (#413).
    let (mut data, mut assembly) = (data, assembly);
    let swapped = stubs::swap_in(&mut data, &mut assembly, &restored.hooked);
    for row in &swapped.rows {
        left.remove(row);
    }
    if left.is_empty() && count == 0 && swapped.rows.is_empty() {
        return (data, assembly);
    }
    let report = stubs::BodyStubs {
        restorer: Some((restored.initializer, count)),
        hooked: swapped.rows.len(),
        entries: restored.hooked.len(),
        unmatched: swapped.unmatched,
        ..report
    };
    assembly.digest = Some(digest);
    finish(data, assembly, report, &left, &reason)
}

/// `assembly` with `report` holding the stubs `left`, each with `reason`.
fn finish(
    data: Vec<u8>,
    mut assembly: Assembly,
    mut report: stubs::BodyStubs,
    left: &std::collections::BTreeMap<u32, &'static str>,
    reason: &str,
) -> (Vec<u8>, Assembly) {
    if !left.is_empty() {
        report.only_true = stubs::only_true(&assembly, &data);
    }
    report.left = left.iter().map(|(&row, &shape)| (row, (shape, reason.to_owned()))).collect();
    assembly.body_stubs = Some(Box::new(report));
    (data, assembly)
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
/// (#412); with `only`, the one reference of that name (with or without `.dll`, in any case).
/// Empty for an image that is not an assembly or registers no handler.
pub fn embedded_members(image: &Image, only: Option<&str>) -> Vec<crate::members::Member> {
    let Some(assembly) = assembly(image) else { return Vec::new() };
    let analysis = deobf::Analysis::new(image, assembly);
    deobf::embedded::recover(&analysis, only)
        .map_or_else(Vec::new, |embedded| embedded.members.into_iter().map(member).collect())
}

/// The assembly `name` an earlier command recovered from the .NET assembly `file`, whose bytes
/// have `digest`, or why it could not (#439): what `embedded_members` answers, without reading the
/// file's metadata. `None` when nothing is kept, or the assembly is a file next to `file`.
pub fn kept_member(file: &Path, digest: &FileDigest, name: &str) -> Option<crate::members::Member> {
    let kept = Kept::of(digest)?;
    let found = [name, deobf::embedded::plain_name(name)]
        .into_iter()
        .find_map(|name| deobf::embedded::Recovered::kept(&kept, name, false))?;
    beside(file, &found.name).is_none().then(|| member(found))
}

/// The file of the assembly `name` next to `file`, which the CLR loads without asking a handler.
pub fn beside(file: &Path, name: &str) -> Option<std::path::PathBuf> {
    deobf::embedded::beside(file.parent()?, deobf::embedded::plain_name(name))
}

fn member(found: deobf::embedded::Recovered) -> crate::members::Member {
    let source = found.resource.map(crate::members::Source::Resource);
    crate::members::Member { name: found.name, source, bytes: found.bytes }
}

/// The method at `va` of the assembly in `image`, read as C#: what `c` prints for it.
pub fn csharp(image: &Image, assembly: &Assembly, va: u64) -> Result<String, Box<dyn Error>> {
    let mut out = Vec::new();
    lift::methods(image, assembly, &[va], None, &mut out)?;
    Ok(String::from_utf8(out)?)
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
