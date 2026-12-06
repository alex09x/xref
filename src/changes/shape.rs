/*
 * XRef — `changes`: the shape of one function (instructions, blocks, constants)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A paired function whose code differs is compared by its shape: how many instructions it has,
//! how many basic blocks (one at the entry, at every branch target inside it and after every
//! branch, return or trap), and the set of its non-trivial immediates that are not addresses in
//! the image (the code hash abstracts those the same way), and not a small negative number.
//! A pair with the same shape is compared again by all its immediates, frame sizes left out.

use std::collections::BTreeSet;
use std::ops::Range;

use iced_x86::{FlowControl, Instruction, Mnemonic, OpKind, Register};

use crate::image::Image;
use crate::matching::code_hash::in_image;
use crate::matching::nontrivial_imm;
use crate::scan::{decode, immediates};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Shape {
    pub instructions: usize,
    pub blocks: usize,
    pub constants: BTreeSet<u64>,
    /// Every immediate that is not an address in the image, small ones and powers of two too,
    /// without those of an instruction that sets the stack pointer (the frame size).
    pub immediates: BTreeSet<u64>,
}

/// How two shapes of one function differ.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Difference {
    /// Same counts and constants: the code differs in what the shape does not see.
    None,
    /// Same counts, other constants.
    Constants,
    /// Other block or instruction count.
    ControlFlow,
}

impl Shape {
    pub fn of(image: &Image, f: &Range<u64>) -> Self {
        let mut leaders = BTreeSet::new();
        let mut starts = Vec::new();
        let mut shape = Self::default();
        // The first instruction starts a block as the one after a branch does.
        let mut after_branch = true;
        decode(image.code(f).unwrap_or_default(), f.start, |ins| {
            // Bytes that decode as no instruction are none: they are not counted, start no
            // block, and the block a branch before them ended starts at the next instruction.
            if ins.is_invalid() {
                return;
            }
            starts.push(ins.ip());
            if after_branch {
                leaders.insert(ins.ip());
            }
            after_branch = match ins.flow_control() {
                FlowControl::ConditionalBranch | FlowControl::UnconditionalBranch => {
                    leaders.insert(ins.near_branch_target());
                    true
                }
                // `xbegin` goes on, or to its abort handler when the transaction aborts; `xabort`
                // and `xend` share its kind of flow and go on.
                FlowControl::XbeginXabortXend if ins.mnemonic() == Mnemonic::Xbegin => {
                    leaders.insert(ins.near_branch_target());
                    true
                }
                // `Exception` is `ud2` and the other traps the compiler ends a path with.
                FlowControl::IndirectBranch | FlowControl::Return | FlowControl::Interrupt | FlowControl::Exception => {
                    true
                }
                _ => false,
            };
            shape.constants.extend(immediates(ins).filter(|&v| constant(image, v)));
            if !frame(ins) {
                shape.immediates.extend(immediates(ins).filter(|&v| !in_image(image, v)));
            }
        });
        shape.instructions = starts.len();
        // A branch may point between two instructions of the linear decode, or out of the
        // function: a block starts where an instruction of this function does.
        shape.blocks = leaders.iter().filter(|leader| starts.binary_search(leader).is_ok()).count();
        shape
    }

    pub fn difference(&self, other: &Self) -> Difference {
        if self.instructions != other.instructions || self.blocks != other.blocks {
            Difference::ControlFlow
        } else if self.constants != other.constants {
            Difference::Constants
        } else {
            Difference::None
        }
    }

    /// The immediates of `self` that `other` lacks.
    pub fn immediates_without(&self, other: &Self) -> Vec<u64> {
        self.immediates.difference(&other.immediates).copied().collect()
    }

    /// The constants of `self` that `other` lacks.
    pub fn without(&self, other: &Self) -> Vec<u64> {
        self.constants.difference(&other.constants).copied().collect()
    }
}

/// Whether `ins` sets the stack pointer: `sub rsp, N`, `add rsp, N`, `and rsp, -16` and the like
/// size or align the frame, and their immediate is no value of the program.
fn frame(ins: &Instruction) -> bool {
    ins.op_count() > 0
        && ins.op0_kind() == OpKind::Register
        && matches!(ins.op0_register(), Register::RSP | Register::ESP)
}

/// A non-trivial immediate (as `match` counts them) that is neither a small negative number nor
/// an address in the image.
fn constant(image: &Image, v: u64) -> bool {
    nontrivial_imm(v) && v.wrapping_neg() > 64 && !in_image(image, v)
}

#[cfg(test)]
mod tests {
    use super::Shape;
    use crate::image::{Image, Segment};

    /// The shape of `code` as one function at `va`, the start of the only segment of an image of
    /// `size` bytes.
    fn shape_at(va: u64, code: &[u8], size: usize) -> Shape {
        let mut data = code.to_vec();
        data.resize(size.max(code.len()), 0);
        let image = Image {
            segments: vec![Segment { va, offset: 0, size: data.len() }],
            data,
            functions: Vec::new(),
            pointers: Vec::new(),
            imports: Vec::new(),
            symbols: Vec::new(),
            metadata: crate::image_format::Metadata::default(),
        };
        Shape::of(&image, &(va..va + code.len() as u64))
    }

    /// The instruction and block counts of `code` as one function at 0x1000.
    fn counts(code: &[u8]) -> (usize, usize) {
        let shape = shape_at(0x1000, code, code.len());
        (shape.instructions, shape.blocks)
    }

    #[test]
    fn changes_shape_reads_a_number_in_the_range_of_a_position_independent_image_as_a_constant() {
        let constants =
            |va: u64, code: &[u8]| -> Vec<u64> { shape_at(va, code, 0x3000).constants.into_iter().collect() };
        // mov eax, 10000; ret. The image is linked at 0 and reaches its data relative to rip:
        // 10000 lies in the range of its segment and is a number all the same.
        assert_eq!(constants(0, &[0xb8, 0x10, 0x27, 0x00, 0x00, 0xc3]), [10_000]);
        // An image linked at 0x400000 names its data by address: mov eax, 0x402710 holds one.
        assert_eq!(constants(0x40_0000, &[0xb8, 0x10, 0x27, 0x40, 0x00, 0xc3]), [0u64; 0]);
        assert_eq!(constants(0x40_0000, &[0xb8, 0x10, 0x27, 0x00, 0x00, 0xc3]), [10_000]);
    }

    #[test]
    fn changes_shape_reads_small_immediates_and_leaves_the_frame_size_out() {
        let immediates = |code: &[u8]| -> Vec<u64> { shape_at(0, code, 0x3000).immediates.into_iter().collect() };
        // sub rsp, 0x28; mov eax, 10; add rsp, 0x28; ret.
        let code = [0x48, 0x83, 0xec, 0x28, 0xb8, 0x0a, 0x00, 0x00, 0x00, 0x48, 0x83, 0xc4, 0x28, 0xc3];
        assert_eq!(immediates(&code), [10]);
        // lea rsp, [rsp+0x30]; and rsp, -16; ret: the frame only.
        assert_eq!(immediates(&[0x48, 0x8d, 0x64, 0x24, 0x30, 0x48, 0x83, 0xe4, 0xf0, 0xc3]), [0u64; 0]);
    }

    #[test]
    fn changes_shape_starts_a_block_at_a_target_after_a_branch_and_after_a_trap() {
        // jz L; nop; L: ret: the entry, the instruction after the branch and its target.
        assert_eq!(counts(&[0x74, 0x01, 0x90, 0xc3]), (3, 3));
        // jmp into the second byte of `mov al, 0xc3`: no instruction of the function starts there.
        assert_eq!(counts(&[0xeb, 0x01, 0xb0, 0xc3, 0xc3]), (3, 2));
        // jmp past the end of the function: the target is not a block of it.
        assert_eq!(counts(&[0xeb, 0x10, 0x90, 0xc3]), (3, 2));
        // ud2 and ud1 end a path, so the instruction after either starts a block.
        assert_eq!(counts(&[0x0f, 0x0b, 0x90, 0xc3]), (3, 2));
        assert_eq!(counts(&[0x0f, 0xb9, 0xc0, 0x90, 0xc3]), (3, 2));
        // Bytes that decode as no instruction end nothing, and are no block where a branch
        // points at them: jz over two nops to a byte that is no instruction in 64-bit code.
        assert_eq!(counts(&[0x06, 0x90, 0xc3]).1, 1);
        assert_eq!(counts(&[0x74, 0x02, 0x90, 0x90, 0x06, 0xc3]).1, 2);
        // Nor are they counted: the same bytes without the one that is no instruction.
        assert_eq!(counts(&[0x90, 0x90, 0x06]), counts(&[0x90, 0x90]));
        // xbegin to the ret, nop, ret: it goes on or to its abort handler. xend goes on.
        assert_eq!(counts(&[0xc7, 0xf8, 0x01, 0x00, 0x00, 0x00, 0x90, 0xc3]), (3, 3));
        assert_eq!(counts(&[0x0f, 0x01, 0xd5, 0x90, 0xc3]), (3, 1));
    }
}
