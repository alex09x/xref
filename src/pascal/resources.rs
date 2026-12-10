/*
 * XRef — `xref resources`: what the fpc.resources section of a Free Pascal binary holds (#276)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Free Pascal keeps resources of an ELF in `fpc.resources`: a header (root node, count), then a
//! tree of 24-byte nodes (name or id, named and id child counts, children), three levels deep:
//! type, name, language. A language node holds the size and a pointer to the bytes. A PE image
//! keeps them in its resource directory (`pe_resources`).

use std::io::Write;

use object::{Object, ObjectSection};

use crate::commands::Res;
use crate::image::Image;

/// One resource: its type, name, size and where its bytes are.
#[derive(Debug, PartialEq, Eq)]
pub struct Resource {
    pub kind: String,
    pub name: String,
    pub size: u64,
    pub data: u64,
}

/// The most nodes read at one level.
const MAX_CHILDREN: u32 = 1 << 16;

/// A node: `(name or id, named children, id children, first child or data)`.
fn node(image: &Image, at: u64) -> Option<(u64, u32, u32, u64)> {
    let word = |offset: u64| image.read(at + offset, 4).and_then(|b| b.try_into().ok()).map(u32::from_le_bytes);
    Some((image.read_u64(at)?, word(8)?, word(12)?, image.read_u64(at + 16)?))
}

/// A node's name: the text it points at when it is named, else its id.
fn label(image: &Image, value: u64, named: bool) -> String {
    if named {
        let text: Vec<u8> =
            (0..256).map_while(|i| image.read(value + i, 1).map(|b| b[0]).filter(|&b| b != 0)).collect();
        return String::from_utf8_lossy(&text).escape_debug().to_string();
    }
    value.to_string()
}

/// The resource types Windows numbers, as `windres` names them.
fn type_name(id: &str) -> &'static str {
    match id {
        "1" => "CURSOR",
        "2" => "BITMAP",
        "3" => "ICON",
        "4" => "MENU",
        "5" => "DIALOG",
        "6" => "STRING",
        "10" => "RCDATA",
        "12" => "GROUP_CURSOR",
        "14" => "GROUP_ICON",
        "16" => "VERSION",
        "24" => "MANIFEST",
        _ => "",
    }
}

/// The resources under the header at `header`.
pub fn walk(image: &Image, header: u64) -> Vec<Resource> {
    let mut found = Vec::new();
    let Some((_, text_types, number_types, types)) = image.read_u64(header).and_then(|root| node(image, root)) else {
        return found;
    };
    for (index, kind) in children(image, types, text_types, number_types) {
        let (kind_id, text_entries, number_entries, entries) = kind;
        let kind = label(image, kind_id, index < text_types);
        for (index, entry) in children(image, entries, text_entries, number_entries) {
            let (entry_id, text_languages, number_languages, languages) = entry;
            let name = label(image, entry_id, index < text_entries);
            for (_, (_, _, size, data)) in children(image, languages, text_languages, number_languages) {
                found.push(Resource { kind: kind.clone(), name: name.clone(), size: u64::from(size), data });
            }
        }
    }
    found
}

fn children(image: &Image, first: u64, named: u32, ids: u32) -> Vec<(u32, (u64, u32, u32, u64))> {
    let count = named.saturating_add(ids).min(MAX_CHILDREN);
    (0..count).map_while(|index| Some((index, node(image, first + u64::from(index) * 24)?))).collect()
}

/// What the first bytes of a resource say it is.
fn content(image: &Image, resource: &Resource) -> String {
    let Some(head) = image.read(resource.data, usize::try_from(resource.size.min(64)).unwrap_or(0)) else {
        return String::new();
    };
    if let Some(rest) = head.strip_prefix(b"TPF0") {
        // A form: its class name follows as a short string.
        let class = rest.first().and_then(|&len| rest.get(1..=usize::from(len))).map(String::from_utf8_lossy);
        return class.map_or_else(|| "form (TPF0)".to_owned(), |class| format!("form (TPF0) {}", class.escape_debug()));
    }
    let signature = [
        (&b"\x89PNG"[..], "PNG image"),
        (b"\xff\xd8\xff", "JPEG image"),
        (b"GIF8", "GIF image"),
        (b"BM", "bitmap"),
        (b"<?xml", "XML"),
        (b"PK\x03\x04", "zip"),
        (b"\x1f\x8b", "gzip"),
    ];
    if let Some((_, what)) = signature.iter().find(|(magic, _)| head.starts_with(magic)) {
        return (*what).to_owned();
    }
    if !head.is_empty() && head.iter().all(|&b| b.is_ascii_graphic() || b.is_ascii_whitespace()) {
        return "text".to_owned();
    }
    head.iter().take(4).map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(" ")
}

/// `xref resources`: every resource whose name contains `pattern`.
pub fn run(image: &Image, pattern: Option<&str>, out: &mut dyn Write) -> Res {
    let resources = if let Some((base, root)) = super::pe_resources::tree(&image.data) {
        // A PE image: the resource directory (#339).
        super::pe_resources::walk(image, base, root)
    } else {
        let file = object::File::parse(image.data.as_slice())?;
        let Some(section) = file.section_by_name("fpc.resources") else {
            writeln!(out, "no fpc.resources section or PE resource directory: no resources")?;
            return Ok(());
        };
        walk(image, section.address())
    };
    let mut shown = 0_usize;
    let mut bytes = 0_u64;
    for resource in resources.iter().filter(|resource| pattern.is_none_or(|p| resource.name.contains(p))) {
        let known = type_name(&resource.kind);
        let kind = if known.is_empty() { resource.kind.clone() } else { format!("{} ({known})", resource.kind) };
        writeln!(
            out,
            "{:#x}  type {kind}  {}  {} bytes  {}",
            resource.data,
            resource.name,
            resource.size,
            content(image, resource)
        )?;
        shown += 1;
        bytes += resource.size;
    }
    writeln!(out, "{shown} resources, {bytes} bytes")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{Resource, walk};
    use crate::image::{Image, Segment};

    #[test]
    fn the_tree_gives_type_name_size_and_bytes() {
        let mut data = vec![0_u8; 0x100];
        let mut put = |at: usize, bytes: &[u8]| data[at..at + bytes.len()].copy_from_slice(bytes);
        let node = |id: u64, named: u32, ids: u32, sub: u64| {
            [id.to_le_bytes().as_slice(), &named.to_le_bytes(), &ids.to_le_bytes(), &sub.to_le_bytes()].concat()
        };
        // Header -> root (one id type) -> type 10 (one named entry) -> "MAIN" -> one language.
        put(0x00, &0x1020_u64.to_le_bytes());
        put(0x20, &node(0, 0, 1, 0x1038));
        put(0x38, &node(10, 1, 0, 0x1050));
        put(0x50, &node(0x10a0, 0, 1, 0x1068));
        put(0x68, &node(0, 0, 4, 0x10b0));
        put(0xa0, b"MAIN\0");
        put(0xb0, b"TPF0");
        let image = Image { data, segments: vec![Segment { va: 0x1000, offset: 0, size: 0x100 }], ..Image::default() };
        assert_eq!(
            walk(&image, 0x1000),
            [Resource { kind: "10".to_owned(), name: "MAIN".to_owned(), size: 4, data: 0x10b0 }]
        );
    }
}
