/*
 * XRef — an ELF note section at an odd file offset does not stop the load
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */
#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use object::{Object, ObjectSection};
use std::process::Command;

#[test]
fn a_note_section_at_an_odd_offset_does_not_stop_the_load() {
    let dir = std::env::temp_dir().join(format!("xref-elf-notes-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let source = dir.join("plain.c");
    std::fs::write(&source, "int main(void) { return 0; }\n").unwrap();
    let plain = dir.join("plain");
    // Without a build ID note, every note section is read while looking for one.
    let built = Command::new("cc").arg("-Wl,--build-id=none").arg("-o").arg(&plain).arg(&source).status();
    if !built.is_ok_and(|status| status.success()) {
        eprintln!("skipped: no C compiler");
        return;
    }
    // One padding byte, then a GNU note aligned to 1, as BOLT leaves `.note.bolt_info`: its header
    // starts at an odd file offset.
    let pad = dir.join("pad.bin");
    std::fs::write(&pad, [0u8]).unwrap();
    let note = dir.join("note.bin");
    let mut bytes = Vec::new();
    for word in [4u32, 4, 1] {
        bytes.extend(word.to_le_bytes());
    }
    bytes.extend(b"GNU\0odd\0");
    std::fs::write(&note, bytes).unwrap();
    let odd = dir.join("odd");
    let added = Command::new("objcopy")
        .arg("--add-section")
        .arg(format!(".pad={}", pad.display()))
        .args(["--set-section-alignment", ".pad=1", "--add-section"])
        .arg(format!(".note.odd={}", note.display()))
        .args(["--set-section-alignment", ".note.odd=1"])
        .arg(&plain)
        .arg(&odd)
        .status();
    if !added.is_ok_and(|status| status.success()) {
        eprintln!("skipped: no objcopy with --set-section-alignment");
        return;
    }
    let data = std::fs::read(&odd).unwrap();
    let file = object::File::parse(&*data).unwrap();
    let (offset, _) = file.section_by_name(".note.odd").unwrap().file_range().unwrap();
    assert_ne!(offset % 4, 0, "the note must start at an unaligned offset for this test to mean anything");
    let output = Command::new(env!("CARGO_BIN_EXE_xref")).arg("-b").arg(&odd).arg("stats").output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let _ = std::fs::remove_dir_all(&dir);
}
