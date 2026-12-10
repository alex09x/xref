/*
 * XRef — Unity IL2CPP: names and layouts from global-metadata.dat (#350)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A Unity game built with IL2CPP ships its C# as native code in `GameAssembly` (or
//! `libil2cpp.so`) without symbols, and its type, method and field names in
//! `global-metadata.dat`. When xref loads such a binary it looks for the metadata where Unity
//! puts it (or where `XREF_IL2CPP_METADATA` says), names each method's code `Namespace.Type::Method`,
//! reads the field offsets, and finds the data slots through which code reads string literals.

pub mod binary;
mod classes;
pub mod cli;
mod generics;
pub mod metadata;

use std::path::{Path, PathBuf};

use crate::image::Image;
use metadata::Metadata;

/// What the metadata adds to an image.
#[derive(Default)]
pub struct Il2Cpp {
    pub path: PathBuf,
    pub metadata: Metadata,
    /// `(address, method index)` of the methods with native code, sorted by address.
    pub code: Vec<(u64, usize)>,
    /// The offset of each field of each type, when the binary's metadata registration was found.
    pub offsets: Option<Vec<Vec<i32>>>,
    /// `(slot, literal index)` of the slots code reads string literals through.
    pub literal_slots: Vec<(u64, usize)>,
    /// How many generic instances were named.
    pub generic_named: usize,
    /// The binary's types (`Il2CppType`), by type index, when its metadata registration was found.
    pub types: Vec<binary::TypeInfo>,
    /// The types as the classes the pseudo-C names fields by, built on first use.
    classes: std::sync::OnceLock<crate::pascal::Classes>,
    /// Why the metadata next to the binary was not used, when it was not.
    pub error: Option<String>,
}

/// The IL2CPP data of an image, when it has some.
pub fn il2cpp(image: &Image) -> Option<&Il2Cpp> {
    image.metadata.il2cpp.as_deref().filter(|il2cpp| il2cpp.error.is_none())
}

/// Where the `global-metadata.dat` of the binary at `binary` is: `XREF_IL2CPP_METADATA`, else where
/// Unity puts it for a macOS app, a Windows or Linux game, an Android package, or next to it.
pub fn find_metadata(binary: &Path) -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("XREF_IL2CPP_METADATA") {
        return Some(PathBuf::from(path));
    }
    let dir = binary.parent()?;
    let tail = Path::new("il2cpp_data/Metadata/global-metadata.dat");
    let mut candidates = vec![
        dir.join("../Resources/Data").join(tail),
        dir.join("Data").join(tail),
        dir.join("../../assets/bin/Data/Managed/Metadata/global-metadata.dat"),
        dir.join("global-metadata.dat"),
    ];
    if let Ok(entries) = std::fs::read_dir(dir) {
        candidates.extend(
            entries
                .flatten()
                .filter(|entry| entry.file_name().to_string_lossy().ends_with("_Data"))
                .map(|entry| entry.path().join(tail)),
        );
    }
    candidates.into_iter().find(|path| path.is_file())
}

/// Read the IL2CPP metadata of the binary at `path` into `image`, naming its methods.
pub fn attach(image: &mut Image, path: &Path) {
    let Some(metadata_path) = find_metadata(path) else { return };
    let metadata = match std::fs::read(&metadata_path)
        .map_err(|error| error.to_string())
        .and_then(|data| Metadata::parse(&data))
    {
        Ok(metadata) => metadata,
        Err(error) => {
            image.metadata.il2cpp =
                Some(Box::new(Il2Cpp { path: metadata_path, error: Some(error), ..Il2Cpp::default() }));
            return;
        }
    };
    let (code, modules) = binary::method_code(image, &metadata);
    let registration = binary::registration(image, &metadata);
    let offsets = registration.and_then(|base| binary::field_offsets(image, &metadata, base));
    let types = registration.map(|base| binary::types(image, &metadata, base)).unwrap_or_default();
    let literal_slots = binary::literal_slots(image, &metadata);
    let taken: std::collections::HashSet<u64> = image.symbols.iter().map(|(at, _)| *at).collect();
    let mut seen = std::collections::HashSet::new();
    let names: Vec<(u64, String)> = code
        .iter()
        .filter(|(at, _)| !taken.contains(at) && seen.insert(*at))
        .map(|&(at, index)| (at, metadata.method_name(index)))
        .collect();
    image.symbols.extend(names);
    // The generic instances, by the methods and type arguments they were compiled for.
    let generic: Vec<(u64, String)> = registration
        .map(|base| generics::instances(image, &metadata, base, &modules))
        .unwrap_or_default()
        .into_iter()
        .filter(|(at, _)| !taken.contains(at) && seen.insert(*at))
        .collect();
    let generic_named = generic.len();
    image.symbols.extend(generic);
    image.symbols.sort();
    image.metadata.il2cpp = Some(Box::new(Il2Cpp {
        path: metadata_path,
        metadata,
        code,
        offsets,
        literal_slots,
        types,
        generic_named,
        ..Il2Cpp::default()
    }));
}

impl Il2Cpp {
    /// The types as classes for the pseudo-C.
    pub fn classes(&self) -> &crate::pascal::Classes {
        self.classes.get_or_init(|| classes::build(self))
    }

    /// Whether the method whose code starts at `address` is static: its first argument is then
    /// not the object.
    pub fn is_static_at(&self, address: u64) -> bool {
        self.code
            .iter()
            .filter(|(at, _)| *at == address)
            .any(|(_, method)| self.metadata.methods.get(*method).is_some_and(|method| method.flags & 0x10 != 0))
    }

    /// The literal a slot holds.
    pub fn literal_at(&self, slot: u64) -> Option<&str> {
        let index = self.literal_slots.binary_search_by_key(&slot, |(at, _)| *at).ok()?;
        self.metadata.literals.get(self.literal_slots[index].1).map(String::as_str)
    }
}
