/*
 * XRef — tests of Delphi System helpers named by code shape (#372)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

use crate::image::{Image, Segment};

/// Hand-assembled helpers with the shapes the System unit gives them, and one unrelated function.
fn helpers() -> Image {
    let base = 0x1000_u64;
    let mut data = vec![0_u8; 0x220];
    let mut functions = Vec::new();
    let mut put = |at: u64, code: &[u8]| {
        let offset = usize::try_from(at - base).unwrap_or_default();
        data[offset..offset + code.len()].copy_from_slice(code);
        functions.push(at..at + code.len() as u64);
    };
    // TObject.InheritsFrom: walk `[vmt-0x78]` comparing with rdx.
    put(
        0x1000,
        &[
            0x48, 0x89, 0xc8, 0x48, 0x39, 0xd0, 0x74, 0x11, 0x48, 0x8b, 0x40, 0x88, 0x48, 0x85, 0xc0, 0x74, 0x05, 0x48,
            0x8b, 0x00, 0xeb, 0xed, 0x31, 0xc0, 0xc3, 0xb0, 0x01, 0xc3,
        ],
    );
    // @IsClass: nil test, the object's VMT, a tail jump to the walk.
    put(0x1020, &[0x48, 0x85, 0xc9, 0x74, 0x08, 0x48, 0x8b, 0x09, 0xe9, 0xd3, 0xff, 0xff, 0xff, 0x31, 0xc0, 0xc3]);
    // @AsClass: call @IsClass, raise `reInvalidCast` (10 in cl) when it fails, return the object.
    put(
        0x1040,
        &[
            0x53, 0x48, 0x89, 0xcb, 0xe8, 0xd7, 0xff, 0xff, 0xff, 0x84, 0xc0, 0x75, 0x07, 0xb1, 0x0a, 0xe8, 0xac, 0x00,
            0x00, 0x00, 0x48, 0x89, 0xd8, 0x5b, 0xc3,
        ],
    );
    // @IntfClear: clear the variable, then `Release` through the interface's table.
    put(
        0x1060,
        &[
            0x48, 0x8b, 0x01, 0x48, 0x85, 0xc0, 0x74, 0x10, 0x48, 0xc7, 0x01, 0x00, 0x00, 0x00, 0x00, 0x48, 0x89, 0xc1,
            0x48, 0x8b, 0x00, 0xff, 0x60, 0x10, 0xc3,
        ],
    );
    // @GetMem and @FreeMem: the memory manager's first two slots, at 0x1200 and 0x1208, raising
    // `reOutOfMemory` (1) on a nil result and `reInvalidPtr` (2) on a failure.
    put(
        0x1080,
        &[
            0xff, 0x15, 0x7a, 0x01, 0x00, 0x00, 0x48, 0x85, 0xc0, 0x75, 0x07, 0xb1, 0x01, 0xe8, 0x6e, 0x00, 0x00, 0x00,
            0xc3,
        ],
    );
    put(
        0x10d0,
        &[
            0xff, 0x15, 0x32, 0x01, 0x00, 0x00, 0x48, 0x85, 0xc0, 0x74, 0x07, 0xb1, 0x02, 0xe8, 0x1e, 0x00, 0x00, 0x00,
            0xc3,
        ],
    );
    // @UStrClr: clear the variable, decrement `[p-8]`, free `p-0x10` at zero.
    put(
        0x10a0,
        &[
            0x48, 0x8b, 0x11, 0x48, 0x85, 0xd2, 0x74, 0x1c, 0x48, 0xc7, 0x01, 0x00, 0x00, 0x00, 0x00, 0x83, 0x7a, 0xf8,
            0x00, 0x7e, 0x0f, 0xf0, 0xff, 0x4a, 0xf8, 0x75, 0x09, 0x48, 0x8d, 0x4a, 0xf0, 0xe9, 0x0c, 0x00, 0x00, 0x00,
            0xc3,
        ],
    );
    // The error routine the helpers call.
    put(0x1100, &[0xc3]);
    // Another short `is` test that only loads the object's VMT and walks: @AsClass picks @IsClass.
    put(0x1140, &[0x48, 0x85, 0xc9, 0x74, 0x08, 0x48, 0x8b, 0x09, 0xe9, 0xb3, 0xfe, 0xff, 0xff, 0x31, 0xc0, 0xc3]);
    // @ClassCreate: unless told not to, the class's `NewInstance` (`[vmt-0x30]`).
    put(0x1160, &[0x48, 0x89, 0xc8, 0x84, 0xd2, 0x7c, 0x05, 0x48, 0x89, 0xc1, 0xff, 0x50, 0xd0, 0xc3]);
    let mut image =
        Image { data, segments: vec![Segment { va: base, offset: 0, size: 0x220 }], functions, ..Image::default() };
    image.functions.sort_by_key(|range| range.start);
    image
}

#[test]
fn delphi_system_helpers_are_named_by_the_shape_of_their_code() {
    let names = super::rtl_names(&helpers());
    let names: Vec<(u64, &str)> = names.iter().map(|(at, name)| (*at, name.as_str())).collect();
    assert_eq!(
        names,
        [
            (0x1000, "System.TObject.InheritsFrom"),
            (0x1020, "System.@IsClass"),
            (0x1040, "System.@AsClass"),
            (0x1060, "System.@IntfClear"),
            (0x1080, "System.@GetMem"),
            (0x10a0, "System.@UStrClr"),
            (0x10d0, "System.@FreeMem"),
            // The routine `@AsClass` and `@FreeMem` raise their errors through (#401).
            (0x1100, "System.ErrorAt"),
            (0x1160, "System.@ClassCreate"),
        ]
    );
    // A symbol that names the parent walk already is used, not named again.
    let mut image = helpers();
    image.symbols.push((0x1000, "TObject.InheritsFrom".to_owned()));
    let with_symbol = super::rtl_names(&image);
    assert!(!with_symbol.iter().any(|(_, name)| name.ends_with("InheritsFrom")), "{with_symbol:?}");
    assert!(with_symbol.iter().any(|&(at, ref name)| at == 0x1020 && name == "System.@IsClass"), "{with_symbol:?}");
}

#[test]
fn delphi_helper_shapes_found_twice_name_neither() {
    let mut image = helpers();
    // A second copy of @IntfClear makes that shape ambiguous.
    let copy: Vec<u8> = image.data[0x60..0x79].to_vec();
    image.data[0x1c0..0x1d9].copy_from_slice(&copy);
    image.functions.push(0x11c0..0x11d9);
    let names = super::rtl_names(&image);
    assert!(!names.iter().any(|(_, name)| name.ends_with("@IntfClear")), "{names:?}");
    assert!(names.iter().any(|(_, name)| name.ends_with("@UStrClr")), "{names:?}");
}

#[test]
fn free_mem_raising_through_error_names_error_and_error_at() {
    // Delphi 12: `@FreeMem` raises through `Error(code)`, a tail jump to `ErrorAt`, which
    // `@AsClass` calls directly (#401).
    let mut image = helpers();
    // `@FreeMem`'s `call` (at 0x10dd) now goes to 0x1120, which jumps to the routine at 0x1100.
    image.data[0xde..0xe2].copy_from_slice(&0x3e_u32.to_le_bytes());
    image.data[0x120..0x125].copy_from_slice(&[0xe9, 0xdb, 0xff, 0xff, 0xff]);
    image.functions.push(0x1120..0x1125);
    image.functions.sort_by_key(|range| range.start);
    let names = super::rtl_names(&image);
    assert!(names.iter().any(|(at, name)| *at == 0x1100 && name == "System.ErrorAt"), "{names:?}");
    assert!(names.iter().any(|(at, name)| *at == 0x1120 && name == "System.Error"), "{names:?}");
}
