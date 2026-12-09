/*
 * XRef Code — evidence-producing binary analysis
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */
pub mod arm64;
pub mod fat;
pub mod linkage;
pub mod profile;
use std::collections::BTreeSet;

use object::read::macho::MachOFile64;

use crate::image_format::Metadata;

/// Imported slots with their names, and rebased pointer slots with their targets.
pub type Linked = (Vec<(u64, String)>, Vec<(u64, u64)>);

/// The imported slots and rebased pointers of a Mach-O, sorted; its exports and the warnings of
/// whatever could not be read go into `metadata`.
pub fn link(macho: &MachOFile64<'_>, data: &[u8], metadata: &mut Metadata) -> Result<Linked, String> {
    let linkage = linkage::collect(macho, data, metadata.base)?;
    metadata.exports.extend(linkage.exports);
    if let Some(entry) = metadata.entry {
        metadata.exports.insert(entry);
    }
    for (complete, warning) in [
        (linkage.imports_complete, "macho_import_metadata_incomplete"),
        (linkage.fixups_complete, "macho_fixup_metadata_incomplete"),
        (linkage.exports_complete, "macho_export_metadata_incomplete"),
    ] {
        if !complete {
            metadata.warn(warning);
        }
    }
    for warning in linkage.warnings {
        metadata.warn(warning);
    }
    let (mut imports, mut pointers) = (linkage.imports, linkage.pointers);
    imports.sort_unstable();
    pointers.sort_unstable();
    pointers.dedup();
    Ok((imports, pointers))
}

#[derive(Default)]
pub struct Linkage {
    pub imports: Vec<(u64, String)>,
    pub pointers: Vec<(u64, u64)>,
    pub exports: BTreeSet<u64>,
    pub imports_complete: bool,
    pub fixups_complete: bool,
    pub exports_complete: bool,
    pub warnings: Vec<&'static str>,
}
