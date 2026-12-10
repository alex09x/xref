/*
 * XRef — ECMA-335 metadata heaps: #Strings, #US, #Blob and #GUID (#343)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! The heaps the metadata tables index: `#Strings` holds zero-terminated UTF-8 identifiers,
//! `#Blob` and `#US` hold items prefixed by a compressed length (`#US` items are UTF-16 with a
//! final flag byte), and `#GUID` holds 16-byte GUIDs numbered from 1.

// Metadata rows and indexes are at most 24 bits and IL offsets 32: the casts below keep them.
#![allow(clippy::cast_possible_truncation)]

/// A compressed unsigned integer at the start of `bytes` (ECMA-335 II.23.2): its value and length.
pub fn compressed(bytes: &[u8]) -> Option<(u32, usize)> {
    let first = *bytes.first()?;
    if first & 0x80 == 0 {
        return Some((u32::from(first), 1));
    }
    if first & 0xc0 == 0x80 {
        let second = *bytes.get(1)?;
        return Some(((u32::from(first & 0x3f) << 8) | u32::from(second), 2));
    }
    if first & 0xe0 == 0xc0 {
        let rest = bytes.get(1..4)?;
        let value = (u32::from(first & 0x1f) << 24)
            | (u32::from(rest[0]) << 16)
            | (u32::from(rest[1]) << 8)
            | u32::from(rest[2]);
        return Some((value, 4));
    }
    None
}

/// A compressed signed integer (II.23.2): the value is rotated so its sign is the lowest bit.
pub fn compressed_signed(bytes: &[u8]) -> Option<(i32, usize)> {
    let (raw, len) = compressed(bytes)?;
    let bits = match len {
        1 => 7,
        2 => 14,
        _ => 29,
    };
    let magnitude = raw >> 1;
    let value =
        if raw & 1 == 0 { i32::try_from(magnitude).ok()? } else { i32::try_from(magnitude).ok()? - (1 << (bits - 1)) };
    Some((value, len))
}

/// The four heaps, copied out of the image.
#[derive(Default)]
pub struct Heaps {
    pub strings: Vec<u8>,
    pub user_strings: Vec<u8>,
    pub blobs: Vec<u8>,
    pub guids: Vec<u8>,
}

impl Heaps {
    /// The identifier at `index` in `#Strings`.
    pub fn string(&self, index: u32) -> &str {
        let Some(rest) = self.strings.get(index as usize..) else { return "" };
        let end = rest.iter().position(|&b| b == 0).unwrap_or(rest.len());
        std::str::from_utf8(&rest[..end]).unwrap_or("")
    }

    /// The blob at `index` in `#Blob`.
    pub fn blob(&self, index: u32) -> &[u8] {
        let Some(rest) = self.blobs.get(index as usize..) else { return &[] };
        let Some((len, header)) = compressed(rest) else { return &[] };
        rest.get(header..header + len as usize).unwrap_or(&[])
    }

    /// The user string at `index` in `#US` (the low 24 bits of an `ldstr` token).
    pub fn user_string(&self, index: u32) -> Option<String> {
        let rest = self.user_strings.get(index as usize..)?;
        let (len, header) = compressed(rest)?;
        // The length counts the UTF-16 bytes and a final flag byte.
        let bytes = rest.get(header..header + (len as usize).saturating_sub(1))?;
        let units: Vec<u16> = bytes.as_chunks::<2>().0.iter().map(|pair| u16::from_le_bytes(*pair)).collect();
        Some(String::from_utf16_lossy(&units))
    }

    /// Every user string: its `#US` index and text, in heap order.
    pub fn user_string_entries(&self) -> Vec<(u32, String)> {
        let mut entries = Vec::new();
        // Index 0 is the empty entry.
        let mut at = 1_usize;
        while at < self.user_strings.len() {
            let Some((len, header)) = compressed(&self.user_strings[at..]) else { break };
            if len == 0 {
                // Padding at the end of the heap.
                at += header;
                continue;
            }
            if let (Ok(index), Some(text)) = (u32::try_from(at), self.user_string(at as u32)) {
                entries.push((index, text));
            }
            at += header + len as usize;
        }
        entries
    }

    /// The GUID numbered `index` (from 1) in `#GUID`.
    pub fn guid(&self, index: u32) -> Option<[u8; 16]> {
        let start = (index.checked_sub(1)? as usize).checked_mul(16)?;
        self.guids.get(start..start + 16)?.try_into().ok()
    }
}

#[cfg(test)]
mod tests {
    use super::{Heaps, compressed, compressed_signed};

    #[test]
    fn compressed_integers_and_heap_items() {
        assert_eq!(compressed(&[0x03]), Some((3, 1)));
        assert_eq!(compressed(&[0x80, 0x80]), Some((0x80, 2)));
        assert_eq!(compressed(&[0xc0, 0x00, 0x40, 0x00]), Some((0x4000, 4)));
        assert_eq!(compressed_signed(&[0x06]), Some((3, 1)));
        assert_eq!(compressed_signed(&[0x7b]), Some((-3, 1)));
        let heaps = Heaps {
            strings: b"\0Shape\0Area\0".to_vec(),
            // Entry 1: "hi" (4 bytes of UTF-16 and the flag byte).
            user_strings: vec![0, 5, b'h', 0, b'i', 0, 0],
            blobs: vec![0, 2, 0x20, 0x00],
            guids: vec![7; 16],
        };
        assert_eq!(heaps.string(7), "Area");
        assert_eq!(heaps.blob(1), [0x20, 0x00]);
        assert_eq!(heaps.user_string(1).as_deref(), Some("hi"));
        assert_eq!(heaps.user_string_entries(), [(1, "hi".to_owned())]);
        assert_eq!(heaps.guid(1), Some([7; 16]));
        assert_eq!(heaps.guid(0), None);
    }
}
