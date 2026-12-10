/*
 * XRef — pointers to functions in the data of a position-dependent executable (#278)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A PIE says where its data holds pointers: every one needs a relative relocation. A
//! position-dependent executable (`ET_EXEC`) is linked at its address and keeps none, so a
//! VMT slot, a method pointer or a callback table is a plain 64-bit value. An aligned value in
//! data that is the start of a function is taken for a pointer to it; a value that only lies in
//! some segment is not, since such a number is also an ordinary integer.

use std::ops::Range;

use crate::image_format::LoadSegment;

/// `(place, function)` of every aligned 64-bit value in the file-backed data of `segments` that is
/// the start of one of `functions` (sorted by start), sorted by place.
#[cfg(test)]
pub fn scan(data: &[u8], segments: &[LoadSegment], functions: &[Range<u64>]) -> Vec<(u64, u64)> {
    scan_width(data, segments, functions, 8)
}

/// [`scan`] for pointers of `width` bytes, 8 or 4: a 32-bit image's are 4 (#349).
pub fn scan_width(data: &[u8], segments: &[LoadSegment], functions: &[Range<u64>], width: usize) -> Vec<(u64, u64)> {
    let (Some(lowest), Some(highest)) = (functions.first(), functions.iter().map(|f| f.start).max()) else {
        return Vec::new();
    };
    let starts: Vec<u64> = functions.iter().map(|function| function.start).collect();
    let mut found = Vec::new();
    for segment in segments.iter().filter(|segment| !segment.executable) {
        let (Ok(offset), Ok(size)) = (usize::try_from(segment.file_offset), usize::try_from(segment.file_size)) else {
            continue;
        };
        let Some(bytes) = offset.checked_add(size).and_then(|end| data.get(offset..end)) else { continue };
        // The first aligned address of the segment.
        let skip = usize::try_from(segment.va.next_multiple_of(width as u64) - segment.va).unwrap_or(0);
        for (index, chunk) in bytes.get(skip..).unwrap_or_default().chunks_exact(width).enumerate() {
            let value = chunk.iter().rev().fold(0_u64, |value, &byte| (value << 8) | u64::from(byte));
            if value < lowest.start || value > highest || starts.binary_search(&value).is_err() {
                continue;
            }
            found.push((segment.va + (skip + index * width) as u64, value));
        }
    }
    found.sort_unstable();
    found.dedup();
    found
}

#[cfg(test)]
mod tests {
    use super::scan;
    use crate::image_format::LoadSegment;

    #[test]
    fn aligned_function_starts_in_data_are_pointers() {
        let mut data = vec![0_u8; 0x40];
        data[0x08..0x10].copy_from_slice(&0x1000_u64.to_le_bytes());
        data[0x10..0x18].copy_from_slice(&0x1004_u64.to_le_bytes()); // inside a function, not a start
        data[0x19..0x21].copy_from_slice(&0x1010_u64.to_le_bytes()); // not aligned
        data[0x20..0x28].copy_from_slice(&0x1010_u64.to_le_bytes());
        let segment = |va, executable| LoadSegment {
            va,
            file_offset: 0,
            file_size: 0x40,
            mem_size: 0x40,
            executable,
            writable: !executable,
        };
        let functions = [0x1000..0x1008, 0x1010..0x1020];
        assert_eq!(scan(&data, &[segment(0x2000, false)], &functions), [(0x2008, 0x1000), (0x2020, 0x1010)]);
        // Code is not scanned for pointers.
        assert_eq!(scan(&data, &[segment(0x2000, true)], &functions), Vec::<(u64, u64)>::new());
        // A 32-bit image's pointers are 4 bytes, 4-aligned (#349).
        let mut data = vec![0_u8; 0x40];
        data[0x04..0x08].copy_from_slice(&0x1000_u32.to_le_bytes());
        data[0x09..0x0d].copy_from_slice(&0x1010_u32.to_le_bytes()); // not aligned
        data[0x0c..0x10].copy_from_slice(&0x1010_u32.to_le_bytes());
        let found = super::scan_width(&data, &[segment(0x2000, false)], &functions, 4);
        assert_eq!(found, [(0x2004, 0x1000), (0x200c, 0x1010)]);
    }
}
