/*
 * XRef — the small thunks that move `self` before a method called through an interface runs
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! An interface reference points inside the object, at the interface's method table. Each entry of
//! that table is a thunk that takes the distance back to the object from the first argument and
//! jumps to the method: `sub rdi, 0x38; jmp TEvent.WaitFor`. Free Pascal writes no unwind entry and
//! no debug information for them, so they lie in the gaps between the known functions. The two
//! instructions with a jump to the start of a known function are taken for one.

use std::ops::Range;

use iced_x86::{FlowControl, Instruction, Mnemonic, OpKind, Register};

use crate::image::Image;

/// A thunk: its code, the distance it takes from the first argument, and where it jumps.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Thunk {
    range: Range<u64>,
    distance: i64,
    target: u64,
}

/// Compilers align a thunk to this many bytes.
const ALIGNMENT: u64 = 16;
/// The most bytes both instructions take.
const LONGEST: usize = 12;

/// The gaps between `functions` (sorted by start) in the code of `image`.
fn gaps(image: &Image) -> Vec<Range<u64>> {
    let mut gaps = Vec::new();
    for code in &image.metadata.code_ranges {
        let mut at = code.start;
        for function in image.functions.iter().filter(|function| function.end > code.start && function.start < code.end)
        {
            if function.start > at {
                gaps.push(at..function.start);
            }
            at = at.max(function.end);
        }
        if at < code.end {
            gaps.push(at..code.end);
        }
    }
    gaps
}

/// `sub r, n` or `add r, -n` on the first argument.
fn distance(instruction: &Instruction, first: Register) -> Option<i64> {
    let immediate = matches!(instruction.op1_kind(), OpKind::Immediate8to64 | OpKind::Immediate32to64);
    if instruction.op_count() != 2 || instruction.op0_register() != first || !immediate {
        return None;
    }
    let value = instruction.immediate(1).cast_signed();
    match instruction.mnemonic() {
        Mnemonic::Sub => Some(value),
        Mnemonic::Add => value.checked_neg(),
        _ => None,
    }
}

/// The thunk at `at`, when the code there is one.
fn thunk_at(image: &Image, at: u64, end: u64, first: Register) -> Option<Thunk> {
    let length = usize::try_from(end - at).unwrap_or(LONGEST).min(LONGEST);
    let mut decoder = iced_x86::Decoder::with_ip(64, image.read(at, length)?, at, iced_x86::DecoderOptions::NONE);
    let distance = distance(&decoder.decode(), first)?;
    let jump = decoder.decode();
    let direct = jump.flow_control() == FlowControl::UnconditionalBranch && jump.op0_kind() == OpKind::NearBranch64;
    direct.then(|| Thunk { range: at..jump.next_ip(), distance, target: jump.near_branch_target() })
}

/// Adds the thunks in the gaps of an x86-64 `image` to its functions.
pub fn add(image: &mut Image) -> Vec<Thunk> {
    // The first integer argument: `rcx` in the Windows convention.
    let first = if image.metadata.kind == crate::image_format::Kind::Pe { Register::RCX } else { Register::RDI };
    let known = |functions: &[Range<u64>], at: u64| functions.binary_search_by_key(&at, |function| function.start);
    let mut found = Vec::new();
    for gap in gaps(image) {
        // The first byte of a gap, then every aligned address.
        let mut at = gap.start;
        while at < gap.end {
            let thunk = thunk_at(image, at, gap.end, first)
                .filter(|thunk| thunk.range.end <= gap.end && known(&image.functions, thunk.target).is_ok());
            at = thunk.as_ref().map_or(at + 1, |thunk| thunk.range.end).next_multiple_of(ALIGNMENT);
            found.extend(thunk);
        }
    }
    image.metadata.adjusting_thunks = found.len();
    if !found.is_empty() {
        image.functions.extend(found.iter().map(|thunk| thunk.range.clone()));
        image.functions.sort_by_key(|range| (range.start, range.end));
    }
    found
}

/// Names `thunks` after the method each reaches, once the methods have their names:
/// `thunk_38_TEvent.WaitFor`.
pub fn name(image: &mut Image, thunks: &[Thunk]) {
    let names: Vec<(u64, String)> = thunks
        .iter()
        .filter_map(|thunk| {
            let name = crate::names::at(image, thunk.target)?;
            let sign = if thunk.distance < 0 { "minus_" } else { "" };
            Some((thunk.range.start, format!("thunk_{sign}{:x}_{name}", thunk.distance.unsigned_abs())))
        })
        .collect();
    image.symbols.extend(names);
    image.symbols.sort_unstable();
}

#[cfg(test)]
mod tests {
    use super::{add, name};
    use crate::image::{Image, Segment};
    use crate::image_format::Metadata;

    #[test]
    fn a_thunk_between_functions_is_a_function_named_after_its_method() {
        let mut data = vec![0x90_u8; 0x80];
        data[0] = 0xc3;
        // 0x1010: sub rdi, 0x38; jmp 0x1000. 0x1020: add rdi, -0x10; jmp 0x1000.
        data[0x10..0x19].copy_from_slice(&[0x48, 0x83, 0xef, 0x38, 0xe9, 0xe7, 0xff, 0xff, 0xff]);
        data[0x20..0x29].copy_from_slice(&[0x48, 0x83, 0xc7, 0xf0, 0xe9, 0xd7, 0xff, 0xff, 0xff]);
        // 0x1030: sub rdi, 8; jmp 0x1002, inside a function. 0x1040: sub rsi, 8; jmp 0x1000.
        data[0x30..0x39].copy_from_slice(&[0x48, 0x83, 0xef, 0x08, 0xe9, 0xc9, 0xff, 0xff, 0xff]);
        data[0x40..0x49].copy_from_slice(&[0x48, 0x83, 0xee, 0x08, 0xe9, 0xb7, 0xff, 0xff, 0xff]);
        let code = 0x1000..0x1080;
        let mut image = Image {
            data,
            segments: vec![Segment { va: 0x1000, offset: 0, size: 0x80 }],
            functions: vec![0x1000..0x1008, 0x1070..0x1080],
            symbols: vec![(0x1000, "TEvent.WaitFor".to_owned())],
            metadata: Metadata { code_ranges: vec![code], ..Metadata::default() },
            ..Image::default()
        };
        let thunks = add(&mut image);
        name(&mut image, &thunks);
        assert_eq!(image.functions, [0x1000..0x1008, 0x1010..0x1019, 0x1020..0x1029, 0x1070..0x1080]);
        assert_eq!(image.metadata.adjusting_thunks, 2);
        let names: Vec<&str> = image.symbols.iter().map(|(_, name)| name.as_str()).collect();
        assert_eq!(names, ["TEvent.WaitFor", "thunk_38_TEvent.WaitFor", "thunk_10_TEvent.WaitFor"]);
    }
}
