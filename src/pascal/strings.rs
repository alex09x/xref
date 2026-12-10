/*
 * XRef — Free Pascal AnsiString and UnicodeString constants as C literals (#280)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A Free Pascal string constant is its text, ended by a zero, after a header: the code page, the
//! element size (1 for `AnsiString`, 2 for `UnicodeString`), a reference count of -1 (a constant)
//! and the length. Code passes the address of the text. FPC 3.3 packs the header in 16 bytes
//! (`Ref` is 32 bits); FPC 3.2 takes 24 (padding, then a 64-bit `Ref`).

use crate::image::Image;
use crate::image_format::Pascal;

/// The longest constant read, in elements.
const MAX_LENGTH: u64 = 1 << 16;

/// The header layouts: its size before the text, where `Ref` is in it and how wide.
const LAYOUTS: [(u64, u64, usize); 2] = [(16, 4, 4), (24, 8, 8)];

/// The Free Pascal string constant whose text starts at `va`, as a C literal (`u"..."` for a
/// `UnicodeString`); none for anything else.
pub fn literal(image: &Image, va: u64) -> Option<String> {
    if image.metadata.pascal == Pascal::Delphi {
        // Delphi (#337): the same fields, but `Ref` and the length are 32 bits each, right before
        // the text.
        return read(image, va, (12, 4, 4), 4);
    }
    if image.metadata.pascal != Pascal::Fpc {
        return None;
    }
    LAYOUTS.into_iter().find_map(|layout| read(image, va, layout, 8))
}

fn read(image: &Image, va: u64, (size, ref_at, ref_width): (u64, u64, usize), length_width: usize) -> Option<String> {
    let header = va.checked_sub(size)?;
    let element = u16::from_le_bytes(image.read(header + 2, 2)?.try_into().ok()?);
    let reference = image.read(header + ref_at, ref_width)?;
    // A constant's count is -1: every byte set.
    if !matches!(element, 1 | 2) || reference.iter().any(|&b| b != 0xff) {
        return None;
    }
    let mut length = [0_u8; 8];
    length[..length_width].copy_from_slice(image.read(va - length_width as u64, length_width)?);
    let length = u64::from_le_bytes(length);
    if length == 0 || length > MAX_LENGTH {
        return None;
    }
    let bytes = usize::try_from(length * u64::from(element)).ok()?;
    let text = image.read(va, bytes)?;
    // The terminating zero element.
    if image.read(va + bytes as u64, usize::from(element))?.iter().any(|&b| b != 0) {
        return None;
    }
    if element == 1 {
        let text = std::str::from_utf8(text).ok()?;
        return Some(format!("{text:?}"));
    }
    let units: Vec<u16> = text.as_chunks::<2>().0.iter().map(|pair| u16::from_le_bytes(*pair)).collect();
    let text = String::from_utf16(&units).ok()?;
    Some(format!("u{text:?}"))
}

#[cfg(test)]
mod tests {
    use super::literal;
    use crate::image::{Image, Segment};
    use crate::image_format::Pascal;

    fn image(data: Vec<u8>) -> Image {
        let mut image =
            Image { segments: vec![Segment { va: 0x1000, offset: 0, size: data.len() }], data, ..Image::default() };
        image.metadata.pascal = Pascal::Fpc;
        image
    }

    #[test]
    fn ansi_and_unicode_constants_of_both_layouts() {
        // FPC 3.3: code page 1200, element 2, Ref -1 (32 bits), length 3, "tif" in UTF-16, a zero.
        let mut data = vec![0_u8; 0x10];
        data.extend_from_slice(&1200_u16.to_le_bytes());
        data.extend_from_slice(&2_u16.to_le_bytes());
        data.extend_from_slice(&(-1_i32).to_le_bytes());
        data.extend_from_slice(&3_u64.to_le_bytes());
        data.extend_from_slice(&[b't', 0, b'i', 0, b'f', 0, 0, 0]);
        // FPC 3.2: code page 65001, element 1, padding, Ref -1 (64 bits), length 2, "ok", a zero.
        data.extend_from_slice(&65001_u16.to_le_bytes());
        data.extend_from_slice(&1_u16.to_le_bytes());
        data.extend_from_slice(&[0; 4]);
        data.extend_from_slice(&(-1_i64).to_le_bytes());
        data.extend_from_slice(&2_u64.to_le_bytes());
        data.extend_from_slice(b"ok\0\0");
        let image = image(data);
        assert_eq!(literal(&image, 0x1020).as_deref(), Some("u\"tif\""));
        assert_eq!(literal(&image, 0x1040).as_deref(), Some("\"ok\""));
        // Inside the text, or with a count that is not -1: not a constant's start.
        assert_eq!(literal(&image, 0x1022), None);
        let mut other = image.data;
        other[0x14] = 0;
        assert_eq!(literal(&self::image(other), 0x1020), None);
    }

    /// Delphi (#337): padding, code page 1200, element 2, a 32-bit `Ref` of -1 and a 32-bit length
    /// right before the UTF-16 text.
    #[test]
    fn a_delphi_unicode_constant() {
        let mut data = vec![0_u8; 4];
        data.extend_from_slice(&1200_u16.to_le_bytes());
        data.extend_from_slice(&2_u16.to_le_bytes());
        data.extend_from_slice(&(-1_i32).to_le_bytes());
        data.extend_from_slice(&5_u32.to_le_bytes());
        data.extend_from_slice(&[b'l', 0, b'i', 0, b'm', 0, b'i', 0, b't', 0, 0, 0]);
        let mut image = image(data);
        image.metadata.pascal = Pascal::Delphi;
        assert_eq!(literal(&image, 0x1010).as_deref(), Some("u\"limit\""));
        assert_eq!(literal(&image, 0x1012), None);
    }
}
