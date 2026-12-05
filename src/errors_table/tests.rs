/*
 * XRef — Unit tests of `errors` on hand-assembled images
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

#![allow(clippy::unwrap_used)]

use super::{Options, run};
use crate::image::{Image, Segment};

/// A `Display` at 0x1000 dispatching through a jump table at 0x1200: a plain-string arm, a
/// template arm, an arm with no text and a trailing entry that falls into the shared tail; and a
/// function at 0x1100 reading a pointer table (0x1240) and a length table (0x1260).
fn make_img() -> Image {
    let mut data = vec![0u8; 0x400];
    let mut put = |va: usize, bytes: &[u8]| data[va - 0x1000..va - 0x1000 + bytes.len()].copy_from_slice(bytes);
    put(
        0x1000,
        &[
            0x48, 0x8d, 0x0d, 0xf9, 0x01, 0x00, 0x00, // lea rcx, [0x1200]
            0x48, 0x63, 0x04, 0xb9, // movsxd rax, dword [rcx+rdi*4]
            0x48, 0x01, 0xc8, // add rax, rcx
            0xff, 0xe0, // jmp rax
            0xba, 0x0d, 0x00, 0x00, 0x00, // 0x1010: mov edx, 13
            0x48, 0x8d, 0x35, 0xe4, 0x02, 0x00, 0x00, // lea rsi, [0x1300]
            0xeb, 0x22, // jmp 0x1040
            0x48, 0x8d, 0x15, 0xfb, 0x02, 0x00, 0x00, // 0x101e: lea rdx, [0x1320]
            0xeb, 0x19, // jmp 0x1040
            0x31, 0xc0, // 0x1027: xor eax, eax
            0xc3, // ret
        ],
    );
    put(0x102a, &[0x90; 0x16]);
    put(0x1040, &[0xe8, 0, 0, 0, 0, 0xc3]); // call 0x1045; ret
    put(
        0x1100,
        &[
            0x48, 0x8d, 0x05, 0x39, 0x01, 0x00, 0x00, // lea rax, [0x1240]
            0x48, 0x63, 0x0c, 0xb8, // movsxd rcx, dword [rax+rdi*4]
            0x48, 0x01, 0xc1, // add rcx, rax
            0x48, 0x8d, 0x15, 0x4b, 0x01, 0x00, 0x00, // lea rdx, [0x1260]
            0x48, 0x8b, 0x14, 0xfa, // mov rdx, [rdx+rdi*8]
            0xc3,
        ],
    );
    for (i, arm) in [0x1010i32, 0x101e, 0x1027, 0x1040].into_iter().enumerate() {
        put(0x1200 + i * 4, &(arm - 0x1200).to_le_bytes());
    }
    for (i, offset) in [0x100i32, 0x110, 0x120].into_iter().enumerate() {
        put(0x1240 + i * 4, &offset.to_le_bytes());
    }
    for (i, len) in [11u64, 12, 5].into_iter().enumerate() {
        put(0x1260 + i * 8, &len.to_le_bytes());
    }
    put(0x1300, b"alpha message");
    put(0x1320, b"\x05beta \xc0\x06 gamma\x00");
    put(0x1340, b"first plain");
    put(0x1350, b"second plain");
    put(0x1360, b"third");
    Image {
        data,
        segments: vec![Segment { va: 0x1000, offset: 0, size: 0x400 }],
        functions: vec![0x1000..0x1080, 0x1100..0x1140],
        ..Image::default()
    }
}

fn errors(image: &Image, target: &str, table: Option<u64>, json: bool) -> Result<String, String> {
    let options = Options { target: target.to_owned(), table, back: 1, diff: None, json };
    let mut out = Vec::new();
    run(image, &options, &mut out).map_err(|e| e.to_string())?;
    String::from_utf8(out).map_err(|e| e.to_string())
}

#[test]
fn errors_table_lists_every_arm_with_its_template() {
    let image = make_img();
    let listing = errors(&image, "alpha mess", None, false).unwrap();
    assert_eq!(
        listing,
        "function 0x1000..0x1080  table 0x1200  jump table  3 variants  confidence medium (1 of 3 arms name no text)\n\
         note: 1 trailing table entries enter shared code by fall-through and are not counted as variants\n\
         0 (0x0)  \"alpha message\"  0 placeholders\n\
         1 (0x1)  \"beta {} gamma\"  1 placeholders\n\
         2 (0x2)  (no text)\n"
    );
    // A later piece of a template finds the enum through the template start; so does an address.
    assert_eq!(errors(&image, "gamma", None, false).unwrap(), listing);
    assert_eq!(errors(&image, "0x1027", None, false).unwrap(), listing);
}

#[test]
fn errors_table_reads_a_pointer_length_data_table() {
    let image = make_img();
    let listing = errors(&image, "second plain", None, false).unwrap();
    assert!(
        listing.starts_with("function 0x1100..0x1140  table 0x1240  data table (pointer/length pairs"),
        "{listing}"
    );
    assert!(listing.ends_with(
        "0 (0x0)  \"first plain\"  0 placeholders\n1 (0x1)  \"second plain\"  0 placeholders\n2 (0x2)  \"third\"  0 placeholders\n"
    ));
    assert!(listing.contains("confidence high\n"));
}

#[test]
fn errors_table_json_carries_the_rows_and_the_tier() {
    let image = make_img();
    let json: serde_json::Value = serde_json::from_str(&errors(&image, "alpha", None, true).unwrap()).unwrap();
    assert_eq!(json["schema_version"], 1);
    assert_eq!(json["form"], "jump_table");
    assert_eq!(json["table"], 0x1200);
    assert_eq!(json["confidence"], "medium");
    assert_eq!(json["rows"][1]["template"], "beta {} gamma");
    assert_eq!(json["rows"][1]["placeholders"], 1);
    assert!(json["rows"][2]["template"].is_null());
}

#[test]
fn errors_table_refuses_missing_texts_and_unknown_tables() {
    let image = make_img();
    assert!(errors(&image, "not in the image", None, false).unwrap_err().contains("not found"));
    let wrong = errors(&image, "alpha", Some(0x9999), false).unwrap_err();
    assert!(wrong.contains("no table at 0x9999") && wrong.contains("table 0x1200"), "{wrong}");
    assert!(errors(&image, "0x1027", Some(0x9999), false).is_err());
}

/// `make_img` with `bytes` written at `va`.
fn patched(va: usize, bytes: &[u8]) -> Image {
    let mut image = make_img();
    image.data[va - 0x1000..va - 0x1000 + bytes.len()].copy_from_slice(bytes);
    image
}

#[test]
fn errors_table_keeps_data_rows_holding_a_newline() {
    let image = patched(0x1350, b"second\nplain");
    let listing = errors(&image, "first plain", None, false).unwrap();
    assert!(listing.contains("1 (0x1)  \"second\\nplain\"  0 placeholders\n"), "{listing}");
    assert!(listing.contains("2 (0x2)  \"third\""), "{listing}");
}

#[test]
fn errors_table_takes_a_four_byte_read_for_no_length_table() {
    // mov edx, dword [rdx+rdi*8]: scale 8, but only four bytes read.
    let image = patched(0x1115, &[0x8b, 0x14, 0xfa, 0x90]);
    assert!(errors(&image, "first plain", None, false).is_err());
}

#[test]
fn errors_table_adds_the_displacement_of_a_register_based_load() {
    // lea rdx, [0x1258]; mov rdx, [rdx+rdi*8+8]; ret: the length table still starts at 0x1260.
    let image = patched(0x110e, &[0x48, 0x8d, 0x15, 0x43, 0x01, 0x00, 0x00, 0x48, 0x8b, 0x54, 0xfa, 0x08, 0xc3]);
    let listing = errors(&image, "second plain", None, false).unwrap();
    assert!(listing.contains("table 0x1240  data table") && listing.contains("2 (0x2)  \"third\""), "{listing}");
}

#[test]
fn errors_table_rates_a_listing_without_rows_low() {
    let empty = super::Enum { function: 0..1, table: 0, form: super::Form::JumpTable, rows: Vec::new(), dropped: 2 };
    assert_eq!(empty.confidence().tier, "low");
}
