/*
 * xref — Ultra blazing fast cross-references of an x86-64 ELF binary
 * Copyright (c) 2026 Alexander Panasenko
 *
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Jump tables: where they end, and which jump goes through one.

use super::{arm_indices, tables};
use crate::image::{Image, Segment};

/// Two dispatches over adjacent tables: the first checked by `cmp eax, 4; ja`, the second
/// unchecked but followed by a third table the function also names (#203).
#[test]
#[allow(clippy::cast_possible_truncation)] // Small fixture offsets.
fn a_table_ends_at_its_range_check_or_at_the_next_named_address() {
    let mut data = vec![0xc3u8; 0x300];
    let code: &[u8] = &[
        0x83, 0xf8, 0x02, // 0x1000: cmp eax, 2 (3 of the 5 entries before the next table)
        0x77, 0x4b, // 0x1003: ja 0x1050
        0x48, 0x8d, 0x0d, 0xf4, 0x01, 0x00, 0x00, // 0x1005: lea rcx, [rip+0x1f4] (0x1200)
        0x48, 0x63, 0x04, 0x81, // 0x100c: movsxd rax, dword [rcx+rax*4]
        0x48, 0x01, 0xc8, // 0x1010: add rax, rcx
        0xff, 0xe0, // 0x1013: jmp rax
        0x48, 0x8d, 0x15, 0xf8, 0x01, 0x00, 0x00, // 0x1015: lea rdx, [rip+0x1f8] (0x1214)
        0x48, 0x63, 0x04, 0x9a, // 0x101c: movsxd rax, dword [rdx+rbx*4]
        0x48, 0x01, 0xd0, // 0x1020: add rax, rdx
        0xff, 0xe0, // 0x1023: jmp rax
        0x48, 0x8d, 0x35, 0xf8, 0x01, 0x00, 0x00, // 0x1025: lea rsi, [rip+0x1f8] (0x1224)
    ];
    data[..code.len()].copy_from_slice(code);
    // Five entries at 0x1200, four at 0x1214, two at 0x1224; every arm is in the function.
    let mut put = |base: u64, arms: &[u64]| {
        for (i, &arm) in (0u64..).zip(arms) {
            let at = (base - 0x1000 + i * 4) as usize;
            let offset = (arm.cast_signed() - base.cast_signed()) as i32;
            data[at..at + 4].copy_from_slice(&offset.to_le_bytes());
        }
    };
    put(0x1200, &[0x1030, 0x1038, 0x1040, 0x1048, 0x1050]);
    put(0x1214, &[0x1060, 0x1068, 0x1070, 0x1078]);
    put(0x1224, &[0x1080, 0x1088]);
    let image = Image {
        data,
        segments: vec![Segment { va: 0x1000, offset: 0, size: 0x300 }],
        functions: vec![0x1000..0x1100, 0x1100..0x1101],
        ..Image::default()
    };
    let found = tables(&image, &(0x1000..0x1100));
    assert_eq!(found.len(), 2);
    assert_eq!((found[0].base, found[0].arms.len()), (0x1200, 3), "range check cmp eax, 2; ja");
    assert_eq!((found[1].base, found[1].arms.len()), (0x1214, 4), "stops at the next named table");
}

/// clang lets the entries of indices that the code never has point behind the function.
#[test]
fn an_entry_that_points_behind_the_function_is_no_end_of_the_table() {
    // lea rcx, [rip+0x1f9]; movsxd rax, [rcx+rax*4]; add rax, rcx; jmp rax; ret
    let code = [0x48, 0x8d, 0x0d, 0xf9, 0x01, 0, 0, 0x48, 0x63, 0x04, 0x81, 0x48, 0x01, 0xc8, 0xff, 0xe0, 0xc3];
    let mut data = vec![0xcc_u8; 0x300];
    data[..code.len()].copy_from_slice(&code);
    for (at, arm) in [(0x200, 0x10_i32), (0x204, 0x11), (0x208, 0x10), (0x20c, 0x11), (0x210, 0x11)] {
        data[at..at + 4].copy_from_slice(&(arm - 0x200).to_le_bytes());
    }
    let segments = vec![Segment { va: 0x1000, offset: 0, size: 0x300 }];
    let function = 0x1000..0x1011;
    let image = Image { data, segments, functions: std::iter::once(function.clone()).collect(), ..Image::default() };
    let found = tables(&image, &function);
    assert_eq!(found.iter().map(|table| table.arms.clone()).collect::<Vec<_>>(), [[0x1010, super::NOWHERE, 0x1010]]);
}

/// A check followed by a call says nothing about the register the call returns, so the table
/// after it keeps all four entries (review of #206).
#[test]
#[allow(clippy::cast_possible_truncation)] // Small fixture offsets.
fn a_range_check_before_a_call_does_not_bound_a_later_table() {
    let mut data = vec![0xc3u8; 0x300];
    let code: &[u8] = &[
        0x83, 0xf8, 0x01, // 0x1000: cmp eax, 1
        0x72, 0x10, // 0x1003: jb 0x1015
        0xe8, 0x00, 0x00, 0x00, 0x00, // 0x1005: call 0x100a
        0x48, 0x8d, 0x0d, 0xef, 0x01, 0x00, 0x00, // 0x100a: lea rcx, [rip+0x1ef] (0x1200)
        0x48, 0x63, 0x04, 0x81, // 0x1011: movsxd rax, dword [rcx+rax*4]
        0x48, 0x01, 0xc8, // 0x1015: add rax, rcx
        0xff, 0xe0, // 0x1018: jmp rax
    ];
    data[..code.len()].copy_from_slice(code);
    for (i, arm) in (0u64..).zip([0x1030u64, 0x1038, 0x1040, 0x1048]) {
        let at = (0x200 + i * 4) as usize;
        data[at..at + 4].copy_from_slice(&((arm.cast_signed() - 0x1200) as i32).to_le_bytes());
    }
    data[0x210..0x214].copy_from_slice(&0i32.to_le_bytes()); // ends the table
    let image = Image {
        data,
        segments: vec![Segment { va: 0x1000, offset: 0, size: 0x300 }],
        functions: vec![0x1000..0x1100, 0x1100..0x1101],
        ..Image::default()
    };
    let found = tables(&image, &(0x1000..0x1100));
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].arms.len(), 4, "a check before a call must not bound the table");
}

/// Code linked at a fixed address names its tables by a displacement: one of distances and
/// one of addresses.
#[test]
fn a_table_named_by_its_address_has_arms_too() {
    let mut data = vec![0xc3u8; 0x300];
    let code: &[u8] = &[
        0x3c, 0x02, // 0x401000: cmp al, 2
        0x77, 0x4c, // 0x401002: ja 0x401050
        0x0f, 0xb6, 0xc0, // 0x401004: movzx eax, al
        0x48, 0x63, 0x04, 0x85, 0x00, 0x12, 0x40, 0x00, // 0x401007: movsxd rax, [rax*4+0x401200]
        0x48, 0x8d, 0x80, 0x00, 0x12, 0x40, 0x00, // 0x40100f: lea rax, [rax+0x401200]
        0xff, 0xe0, // 0x401016: jmp rax
        0x83, 0xfa, 0x01, // 0x401018: cmp edx, 1
        0x77, 0x33, // 0x40101b: ja 0x401050
        0xff, 0x24, 0xd5, 0x10, 0x12, 0x40, 0x00, // 0x40101d: jmp [rdx*8+0x401210]
    ];
    data[..code.len()].copy_from_slice(code);
    for (at, arm) in [(0x200, 0x40_1030_i32), (0x204, 0x40_1038), (0x208, 0x40_1040), (0x20c, 0x40_1048)] {
        data[at..at + 4].copy_from_slice(&(arm - 0x40_1200).to_le_bytes());
    }
    for (at, arm) in [(0x210, 0x40_1040_u64), (0x218, 0x40_1048), (0x220, 0x40_1050)] {
        data[at..at + 8].copy_from_slice(&arm.to_le_bytes());
    }
    let mut image = Image {
        data,
        segments: vec![Segment { va: 0x40_1000, offset: 0, size: 0x300 }],
        functions: vec![0x40_1000..0x40_1100, 0x40_1100..0x40_1101],
        ..Image::default()
    };
    // In an image the loader may move, a displacement is no address.
    assert!(tables(&image, &(0x40_1000..0x40_1100)).is_empty());
    image.metadata.base = 0x40_0000;
    let found = tables(&image, &(0x40_1000..0x40_1100));
    let seen: Vec<_> =
        found.iter().map(|table| (table.dispatch, table.jump, table.base, table.arms.clone(), table.bounded)).collect();
    assert_eq!(
        seen,
        [
            (0x40_1007, Some(0x40_1016), 0x40_1200, vec![0x40_1030, 0x40_1038, 0x40_1040], true),
            (0x40_101d, Some(0x40_101d), 0x40_1210, vec![0x40_1040, 0x40_1048], true),
        ]
    );
}

/// An arm outside of the function is a tail call, and the block made for it holds no address of the
/// code (#470).
#[test]
fn an_arm_outside_of_the_function_is_a_tail_call() -> Result<(), Box<dyn std::error::Error>> {
    let mut data = vec![0xccu8; 0x300];
    let code: &[u8] = &[
        0x83, 0xff, 0x01, // 0x401000: cmp edi, 1
        0x77, 0x0f, // 0x401003: ja 0x401014
        0x89, 0xf8, // 0x401005: mov eax, edi
        0xff, 0x24, 0xc5, 0x00, 0x12, 0x40, 0x00, // 0x401007: jmp [rax*8+0x401200]
        0xb8, 0x2a, 0x00, 0x00, 0x00, 0xc3, // 0x40100e: mov eax, 42; ret
        0x8d, 0x47, 0x05, // 0x401014: lea eax, [rdi+5]
        0x89, 0x06, // 0x401017: mov [rsi], eax
        0xc3, // 0x401019: ret
    ];
    data[..code.len()].copy_from_slice(code);
    data[0x100..0x104].copy_from_slice(&[0x8d, 0x04, 0x3f, 0xc3]); // lea eax, [rdi+rdi]; ret
    for (at, arm) in [(0x200, 0x40_100e_u64), (0x208, 0x40_1100), (0x210, 0)] {
        data[at..at + 8].copy_from_slice(&arm.to_le_bytes());
    }
    let mut image = Image {
        data,
        segments: vec![Segment { va: 0x40_1000, offset: 0, size: 0x300 }],
        functions: vec![0x40_1000..0x40_101a, 0x40_1100..0x40_1104],
        ..Image::default()
    };
    image.metadata.base = 0x40_0000;
    let c = |only_paths_to| {
        let options = crate::c::COptions { only_paths_to, ..Default::default() };
        crate::c::c_one_options(&image, &[], &crate::runtime::RuntimeMap::default(), 0x40_1000, options)
    };
    let whole = c(None)?.1;
    assert!(whole.contains("case 0 (0x0)") && whole.contains("return fn_401100(/* rdi as they are */);"), "{whole}");
    let store = c(Some(0x40_1017))?.1;
    assert!(store.contains("*(u32 *)(arg_1) = ") && !store.contains("fn_401100"), "{store}");
    Ok(())
}

#[test]
fn an_address_belongs_to_the_closest_preceding_arm() {
    let arms = [0x100, 0x180, 0x140, 0x180];
    assert_eq!(arm_indices(&arms, 0x185), [1, 3]);
    assert_eq!(arm_indices(&arms, 0x17f), [2]);
    assert_eq!(arm_indices(&arms, 0xff), Vec::<usize>::new());
}
