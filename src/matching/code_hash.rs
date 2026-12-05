/*
 * xref — Ultra blazing fast cross-references of an x86-64 ELF binary
 * Copyright (c) 2026 Alexander Panasenko
 *
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A hash of a function's instruction stream with its addresses abstracted, so a function that
//! did not change between two builds hashes the same in both although its data, its callees and
//! the function itself moved: RIP-relative operands, branches leaving the function and, in an
//! image with no segment at 0, immediates and displacements pointing into the image count only
//! by kind (see [`in_image`]); branches inside it count by their offset from the function
//! start; opcodes, registers, other immediates and displacements count as they are.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::ops::Range;

use iced_x86::{Instruction, OpKind};

use crate::image::Image;

/// Functions shorter than this many instructions get no hash: stubs like `mov eax, edi; ret`
/// repeat everywhere and say nothing about which copy is which.
const MIN_INSTRUCTIONS: usize = 4;

/// Feeds one instruction of the function `f` into the running hash.
pub(super) fn add(image: &Image, f: &Range<u64>, ins: &Instruction, h: &mut DefaultHasher) {
    (ins.code() as u32).hash(h);
    for i in 0..ins.op_count() {
        let kind = ins.op_kind(i);
        (kind as u8).hash(h);
        match kind {
            OpKind::Register => (ins.op_register(i) as u32).hash(h),
            OpKind::NearBranch16 | OpKind::NearBranch32 | OpKind::NearBranch64 => {
                let target = ins.near_branch_target();
                // Inside the function the offset is the same in an unchanged copy; outside it the
                // callee moved with everything else.
                f.contains(&target).then(|| target - f.start).hash(h);
            }
            OpKind::Memory => {
                (ins.memory_size() as u32).hash(h);
                (ins.segment_prefix() as u32).hash(h);
                if !ins.is_ip_rel_memory_operand() {
                    (ins.memory_base() as u32).hash(h);
                    (ins.memory_index() as u32).hash(h);
                    ins.memory_index_scale().hash(h);
                    let disp = ins.memory_displacement64();
                    (!in_image(image, disp)).then_some(disp).hash(h);
                }
            }
            OpKind::Immediate8
            | OpKind::Immediate8_2nd
            | OpKind::Immediate16
            | OpKind::Immediate32
            | OpKind::Immediate64
            | OpKind::Immediate8to16
            | OpKind::Immediate8to32
            | OpKind::Immediate8to64
            | OpKind::Immediate32to64 => {
                let value = ins.immediate(i);
                (!in_image(image, value)).then_some(value).hash(h);
            }
            _ => {}
        }
    }
}

/// The finished hash, or 0 (no hash) for a function too short to tell copies apart.
pub(super) fn finish(h: &DefaultHasher, instructions: usize) -> u64 {
    if instructions < MIN_INSTRUCTIONS { 0 } else { h.finish().max(1) }
}

/// An absolute address of the image: a value in a loaded segment, unless a segment starts below
/// 0x1000. An ELF position-independent executable or shared object has its lowest segment at 0;
/// the loader places it and its code reaches code and data relative to `rip`, so no immediate or
/// displacement of its code is an address. There a value in the range of a segment is a number:
/// a frame size, a field offset or a limit, whose change is a change of the code. Read as an
/// address it would also depend on the size of the image, which differs between two builds. A
/// Mach-O image has no segment there (`__PAGEZERO` holds no bytes and is not a segment of
/// [`Image`]), so a value in the range of its segments, from 0x100000000 up in an executable,
/// is read as an address whether it is linked as position-independent or not.
pub fn in_image(image: &Image, value: u64) -> bool {
    // No segment of an image the rule reads starts below 0x1000, so a smaller value is a number
    // without looking at the segments: most operands are.
    value >= 0x1000
        && image.segments.iter().all(|s| s.va >= 0x1000)
        && image.segments.iter().any(|s| (s.va..s.va + s.size as u64).contains(&value))
}

#[cfg(test)]
mod tests {
    use std::hash::DefaultHasher;

    use iced_x86::{Decoder, DecoderOptions};

    use super::{add, finish};
    use crate::image::{Image, Segment};

    /// The hash of `nop; nop; mov eax, value; ret` as a function at `va`, the start of the only
    /// segment of a 0x3000-byte image.
    fn hash_of(va: u64, value: u32) -> u64 {
        let mut code = vec![0x90, 0x90, 0xb8];
        code.extend(value.to_le_bytes());
        code.push(0xc3);
        let mut data = code.clone();
        data.resize(0x3000, 0);
        let image = Image {
            segments: vec![Segment { va, offset: 0, size: data.len() }],
            data,
            functions: Vec::new(),
            pointers: Vec::new(),
            imports: Vec::new(),
            symbols: Vec::new(),
            metadata: crate::image_format::Metadata::default(),
        };
        let function = va..va + code.len() as u64;
        let mut hasher = DefaultHasher::new();
        let mut count = 0;
        for instruction in &mut Decoder::with_ip(64, &code, va, DecoderOptions::NONE) {
            add(&image, &function, &instruction, &mut hasher);
            count += 1;
        }
        finish(&hasher, count)
    }

    #[test]
    fn code_hash_sets_an_address_aside_only_in_an_image_linked_at_a_fixed_address() {
        // Linked at 0x400000: 0x402710 and 0x402ee0 are two places of the image, one kind of
        // operand. 10000 and 12000 are outside it: two numbers.
        assert_eq!(hash_of(0x40_0000, 0x40_2710), hash_of(0x40_0000, 0x40_2ee0));
        assert_ne!(hash_of(0x40_0000, 10_000), hash_of(0x40_0000, 12_000));
        // Linked at 0, placed by the loader: 10000 and 12000 lie in the range of the segment and
        // are two numbers all the same.
        assert_ne!(hash_of(0, 10_000), hash_of(0, 12_000));
        assert_ne!(hash_of(0, 10_000), 0);
    }
}
