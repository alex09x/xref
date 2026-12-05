/*
 * XRef — origin: tests of the tag kept in the niche above the sign bit
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! The compiler keeps the tag of an enum in the niche of a `String` capacity: the other variants
//! are numbered from the sign bit, and the decode takes the bit off with an `xor` and keeps a
//! default index for every value below it:
//!
//! ```text
//! mov rax, [rdi]; mov rcx, 0x8000000000000000; xor rcx, rax; test rax, rax
//! mov eax, 0x11; cmovs rax, rcx
//! ```

use iced_x86::Register;

use crate::image::{Image, Segment};
use crate::origin::dispatch::{Tag, tag_of};

const SIGN: u64 = 1 << 63;

/// `mov rax, [rdi]`
const LOAD: &[u8] = &[0x48, 0x8b, 0x07];
/// `mov rcx, 0x8000000000000000`
const SIGN_IN_RCX: &[u8] = &[0x48, 0xb9, 0, 0, 0, 0, 0, 0, 0, 0x80];
/// `xor rcx, rax`
const XOR: &[u8] = &[0x48, 0x31, 0xc1];
/// `test rax, rax`
const TEST: &[u8] = &[0x48, 0x85, 0xc0];
/// `mov eax, 0x11`
const DEFAULT: &[u8] = &[0xb8, 0x11, 0, 0, 0];
/// `cmovs rax, rcx`
const TAKE: &[u8] = &[0x48, 0x0f, 0x48, 0xc1];
/// `lea rdx, [rip]`
const TABLE: &[u8] = &[0x48, 0x8d, 0x15, 0, 0, 0, 0];
/// `movsxd rax, dword ptr [rdx+rax*4]`
const DISPATCH: &[u8] = &[0x48, 0x63, 0x04, 0x82];

/// The tag traced from `dispatch`, which follows `before` in a function at 0x1000.
fn traced(before: &[&[u8]], dispatch: &[u8]) -> Option<Tag> {
    let mut code = before.concat();
    let at = 0x1000 + code.len() as u64;
    code.extend_from_slice(dispatch);
    code.push(0xc3);
    let function = 0x1000..0x1000 + code.len() as u64;
    let image = Image {
        segments: vec![Segment { va: 0x1000, offset: 0, size: code.len() }],
        data: code,
        functions: vec![function.clone()],
        pointers: Vec::new(),
        imports: Vec::new(),
        symbols: Vec::new(),
        metadata: crate::image_format::Metadata::default(),
    };
    tag_of(&image, &function, at)
}

const fn tag(base: Register, displacement: u64, dataful: u64) -> Tag {
    Tag { width: 8, base, displacement, bias: SIGN, dataful: Some(dataful) }
}

#[test]
fn origin_a_tag_in_the_niche_above_the_sign_bit_is_decoded_through_xor_and_the_sign() {
    let taken = traced(&[LOAD, SIGN_IN_RCX, XOR, TEST, DEFAULT, TAKE, TABLE], DISPATCH);
    assert_eq!(taken, Some(tag(Register::RDI, 0, 0x11)));
    let read = taken.unwrap_or(Tag { width: 8, base: Register::None, displacement: 0, bias: 0, dataful: None });
    assert_eq!((read.value(0), read.value(3), read.value(0x11)), (Some(SIGN), Some(SIGN + 3), None));
    // `mov rcx,[rsp+0x70]; mov rdx,rcx; mov rsi,SIGN; xor rdx,rsi; test rcx,rcx; mov ecx,0x11;
    // cmovns rdx,rcx; lea rsi,[rip]; movsxd rax,[rsi+rdx*4]`: the index gives way to the default.
    let given_way = traced(
        &[
            &[0x48, 0x8b, 0x4c, 0x24, 0x70],
            &[0x48, 0x89, 0xca],
            &[0x48, 0xbe, 0, 0, 0, 0, 0, 0, 0, 0x80],
            &[0x48, 0x31, 0xf2],
            &[0x48, 0x85, 0xc9],
            &[0xb9, 0x11, 0, 0, 0],
            &[0x48, 0x0f, 0x49, 0xd1],
            &[0x48, 0x8d, 0x35, 0, 0, 0, 0],
        ],
        &[0x48, 0x63, 0x04, 0x96],
    );
    assert_eq!(given_way, Some(tag(Register::RSP, 0x70, 0x11)));
}

#[test]
fn origin_a_default_set_before_the_load_is_the_dataful_index_when_it_is_a_constant() {
    // `cmovns rcx, rdx` and `movsxd rax, [rsi+rcx*4]`, with rdx set before the tag is loaded.
    let (give_way, table, dispatch): (&[u8], &[u8], &[u8]) =
        (&[0x48, 0x0f, 0x49, 0xca], &[0x48, 0x8d, 0x35, 0, 0, 0, 0], &[0x48, 0x63, 0x04, 0x8e]);
    let constant: &[u8] = &[0xba, 3, 0, 0, 0]; // mov edx, 3
    let found = traced(&[constant, LOAD, SIGN_IN_RCX, XOR, TEST, give_way, table], dispatch);
    assert_eq!(found, Some(tag(Register::RDI, 0, 3)));
    let computed: &[u8] = &[0x89, 0xf2]; // mov edx, esi
    assert_eq!(traced(&[computed, LOAD, SIGN_IN_RCX, XOR, TEST, give_way, table], dispatch), None);
    assert_eq!(traced(&[LOAD, SIGN_IN_RCX, XOR, TEST, give_way, table], dispatch), None, "no default in the window");
}

#[test]
fn origin_a_sign_decode_that_is_not_the_tags_own_gives_no_tag() {
    let other_bit: &[u8] = &[0x48, 0xb9, 0, 0, 0, 0, 0, 0, 0, 0x40]; // mov rcx, 0x4000000000000000
    assert_eq!(traced(&[LOAD, other_bit, XOR, TEST, DEFAULT, TAKE, TABLE], DISPATCH), None);
    let test_rsi: &[u8] = &[0x48, 0x85, 0xf6];
    assert_eq!(traced(&[LOAD, SIGN_IN_RCX, XOR, test_rsi, DEFAULT, TAKE, TABLE], DISPATCH), None, "another register");
    // The register tested held the tag once, but not at the `test`.
    let overwrite: &[u8] = &[0x48, 0x89, 0xf0]; // mov rax, rsi
    assert_eq!(traced(&[LOAD, SIGN_IN_RCX, XOR, overwrite, TEST, DEFAULT, TAKE, TABLE], DISPATCH), None);
    // `xor ecx, eax` clears the upper half and leaves bit 63 of the tag where it was.
    let narrow: &[u8] = &[0x31, 0xc1];
    assert_eq!(traced(&[LOAD, SIGN_IN_RCX, narrow, TEST, DEFAULT, TAKE, TABLE], DISPATCH), None);
    // A 32-bit load has no sign bit to test.
    let short: &[u8] = &[0x8b, 0x07]; // mov eax, [rdi]
    assert_eq!(traced(&[short, SIGN_IN_RCX, XOR, TEST, DEFAULT, TAKE, TABLE], DISPATCH), None);
}
