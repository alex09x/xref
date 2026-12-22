/*
 * XRef — pseudo-C: an operator applied to a sum `lea` computed takes the whole sum (#432)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

use crate::image::{Image, Segment};
use crate::runtime::RuntimeMap;

/// The pseudo-C of `code` as one function at 0x1000.
fn pseudo_c(code: &[u8]) -> String {
    let end = 0x1000 + code.len() as u64;
    let image = Image {
        data: code.to_vec(),
        segments: vec![Segment { va: 0x1000, offset: 0, size: code.len() }],
        functions: std::iter::once(0x1000..end).collect(),
        ..Image::default()
    };
    super::c_one(&image, &[], &RuntimeMap::detect(&image), 0x1000, None, None)
        .map_or_else(|error| error, |(_, text)| text)
}

#[test]
fn a_constant_factor_multiplies_the_whole_sum() {
    // lea eax, [rsi-1]; imul eax, 0x64; mov [rdi], eax
    // lea ecx, [rsi+3]; imul ecx, 0xc; mov [rdi+4], ecx; ret
    let text = pseudo_c(&[
        0x8d, 0x46, 0xff, 0x6b, 0xc0, 0x64, 0x89, 0x07, 0x8d, 0x4e, 0x03, 0x6b, 0xc9, 0x0c, 0x89, 0x4f, 0x04, 0xc3,
    ]);
    assert!(text.contains("= ((arg_1 - 1) * 100);"), "{text}");
    assert!(text.contains("= ((arg_1 + 3) * 12);"), "{text}");
}

#[test]
fn a_difference_a_product_and_a_shift_take_the_whole_sum() {
    // lea rax, [rsi+rcx]; mov r8, rdx; sub r8, rax; mov [rdi], r8
    // lea rax, [rsi+1]; lea r9, [rdx+2]; imul rax, r9; mov [rdi+8], rax
    // lea rax, [rsi+5]; shl rax, 3; mov [rdi+0x10], rax; ret
    let text = pseudo_c(&[
        0x48, 0x8d, 0x04, 0x0e, 0x49, 0x89, 0xd0, 0x49, 0x29, 0xc0, 0x4c, 0x89, 0x07, 0x48, 0x8d, 0x46, 0x01, 0x4c,
        0x8d, 0x4a, 0x02, 0x49, 0x0f, 0xaf, 0xc1, 0x48, 0x89, 0x47, 0x08, 0x48, 0x8d, 0x46, 0x05, 0x48, 0xc1, 0xe0,
        0x03, 0x48, 0x89, 0x47, 0x10, 0xc3,
    ]);
    assert!(text.contains("= (arg_2 - (arg_1 + arg_3));"), "{text}");
    assert!(text.contains("= ((arg_1 + 1) * (arg_2 + 2));"), "{text}");
    assert!(text.contains("= ((arg_1 + 5) << 3);"), "{text}");
}

#[test]
fn an_array_base_is_cast_with_its_byte_offset() {
    // lea r10, [rsi+0x10]; mov r11, [r10+rdx*8]; mov [rdi], r11; ret
    let text = pseudo_c(&[0x4c, 0x8d, 0x56, 0x10, 0x4d, 0x8b, 0x1c, 0xd2, 0x4c, 0x89, 0x1f, 0xc3]);
    assert!(text.contains("((u64 *)(arg_1 + 16))[arg_2]"), "{text}");
}
