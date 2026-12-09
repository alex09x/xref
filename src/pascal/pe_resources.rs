/*
 * XRef — `xref resources` on a PE image: the resource directory tree of `.rsrc` (#339)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A PE image keeps its resources under the resource data directory: a tree three levels deep
//! (type, name, language). A directory is a 16-byte header that counts its named and its numbered
//! entries, then 8-byte entries: a name (an offset to a counted UTF-16 string when the top bit is
//! set, else an id) and an offset to a subdirectory (top bit set) or to a data entry (the bytes'
//! RVA and size). Every offset counts from the start of the tree. Delphi and `FireMonkey` forms are
//! `RCDATA` entries that start with `TPF0`.

use object::LittleEndian as LE;
use object::pe;
use object::read::pe::PeFile64;

use super::resources::Resource;
use crate::image::Image;

/// The most entries read in one directory.
const MAX_ENTRIES: u32 = 1 << 16;
/// The most entries read in the whole tree: a damaged tree whose directories all point at one
/// another ends there.
const MAX_VISITED: usize = 1 << 20;
/// The top bit of an entry's name or offset.
const HIGH: u32 = 1 << 31;

/// The image base and the address of the resource tree of the PE image in `data`, if it has one.
pub fn tree(data: &[u8]) -> Option<(u64, u64)> {
    let file = PeFile64::parse(data).ok()?;
    let base = file.nt_headers().optional_header.image_base.get(LE);
    let directory = file.data_directories().get(pe::IMAGE_DIRECTORY_ENTRY_RESOURCE)?;
    let rva = directory.virtual_address.get(LE);
    (rva != 0 && directory.size.get(LE) != 0).then(|| (base, base + u64::from(rva)))
}

/// The resources of the tree at `root` in an image based at `base`.
pub fn walk(image: &Image, base: u64, root: u64) -> Vec<Resource> {
    let mut found = Vec::new();
    let mut visited = 0_usize;
    for (kind, kinds) in entries(image, root, root) {
        let Some(names) = kinds.checked_sub(HIGH) else { continue };
        for (name, languages) in entries(image, root, root + u64::from(names)) {
            // Every directory read counts, so empty ones end the walk too.
            visited += 1;
            if visited > MAX_VISITED {
                return found;
            }
            let Some(languages) = languages.checked_sub(HIGH) else { continue };
            for (_, entry) in entries(image, root, root + u64::from(languages)) {
                visited += 1;
                if visited > MAX_VISITED {
                    return found;
                }
                if entry & HIGH != 0 {
                    continue;
                }
                let word = |at: u64| image.read(at, 4).and_then(|b| b.try_into().ok()).map(u32::from_le_bytes);
                let at = root + u64::from(entry);
                if let (Some(rva), Some(size)) = (word(at), word(at + 4)) {
                    let resource = Resource {
                        kind: kind.clone(),
                        name: name.clone(),
                        size: u64::from(size),
                        data: base + u64::from(rva),
                    };
                    found.push(resource);
                }
            }
        }
    }
    found
}

/// The entries of the directory at `at`: each one's name (or id) and its offset.
fn entries(image: &Image, root: u64, at: u64) -> Vec<(String, u32)> {
    let half = |at: u64| image.read(at, 2).and_then(|b| b.try_into().ok()).map(u16::from_le_bytes);
    let word = |at: u64| image.read(at, 4).and_then(|b| b.try_into().ok()).map(u32::from_le_bytes);
    let (Some(named), Some(ids)) = (half(at + 12), half(at + 14)) else { return Vec::new() };
    let count = (u32::from(named) + u32::from(ids)).min(MAX_ENTRIES);
    (0..count)
        .map_while(|index| {
            let entry = at + 16 + u64::from(index) * 8;
            let (name, offset) = (word(entry)?, word(entry + 4)?);
            let label = if name & HIGH == 0 {
                name.to_string()
            } else {
                let text = root + u64::from(name & !HIGH);
                let length = usize::from(half(text)?);
                let units: Vec<u16> = image
                    .read(text + 2, length * 2)?
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|b| u16::from_le_bytes(*b))
                    .collect();
                String::from_utf16_lossy(&units).escape_debug().to_string()
            };
            Some((label, offset))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::walk;
    use crate::image::{Image, Segment};
    use crate::pascal::resources::Resource;

    #[test]
    fn the_tree_gives_type_name_size_and_bytes() {
        let mut data = vec![0_u8; 0x100];
        let mut put = |at: usize, bytes: &[u8]| data[at..at + bytes.len()].copy_from_slice(bytes);
        let directory =
            |named: u16, ids: u16| [[0_u8; 12].as_slice(), &named.to_le_bytes(), &ids.to_le_bytes()].concat();
        let entry = |name: u32, offset: u32| [name.to_le_bytes(), offset.to_le_bytes()].concat();
        // Root: one numbered type (10, RCDATA) -> one named entry "TFORM1" -> one language (1033).
        put(0x00, &directory(0, 1));
        put(0x10, &entry(10, 0x8000_0018));
        put(0x18, &directory(1, 0));
        put(0x28, &entry(0x8000_0060, 0x8000_0030));
        put(0x30, &directory(0, 1));
        put(0x40, &entry(1033, 0x48));
        // The data entry: RVA 0x1090 (base 0x40_0000), 4 bytes.
        put(0x48, &[0x90, 0x10, 0, 0, 4, 0, 0, 0]);
        let name: Vec<u8> = std::iter::once(6_u16).chain("TFORM1".encode_utf16()).flat_map(u16::to_le_bytes).collect();
        put(0x60, &name);
        put(0x90, b"TPF0");
        let image =
            Image { data, segments: vec![Segment { va: 0x40_1000, offset: 0, size: 0x100 }], ..Image::default() };
        assert_eq!(
            walk(&image, 0x40_0000, 0x40_1000),
            [Resource { kind: "10".to_owned(), name: "TFORM1".to_owned(), size: 4, data: 0x40_1090 }]
        );
    }
}
