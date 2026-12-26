/*
 * XRef — how an instruction uses the data address it names: reads, writes or takes it (#445)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Position-independent code names a global relative to `rip`; code linked at a fixed address may
//! name it by a 32-bit displacement (`mov eax, [0x20226c]`), with an index or a base for an element
//! of a global array (`[rdi*4+0x20226c]`), by the 64-bit offset of the `movabs` forms `A0`-`A3`, or
//! by an immediate (`mov esi, 0x20226c`). Which of them reads the variable and which stores to it
//! is what the operand's access says.

use iced_x86::{Instruction, InstructionInfoFactory, Mnemonic, OpAccess, OpKind, Register};

use crate::image::Image;
use crate::image_format::Kind;
use crate::scan::named_address;

/// What an instruction does with the address it names.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Access {
    Read,
    Write,
    ReadWrite,
    /// The address itself: `lea`, or an immediate.
    Address,
}

impl Access {
    pub const ALL: [Self; 4] = [Self::Read, Self::Write, Self::ReadWrite, Self::Address];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Write => "write",
            Self::ReadWrite => "read+write",
            Self::Address => "address",
        }
    }
}

/// The lowest address an image linked at a fixed address starts at; one that the loader may move
/// starts at 0.
const FIXED: u64 = 0x1_0000;

/// Whether an immediate in code of `image` may be an address: its addresses do not start at 0, as
/// those of an image that is always moved do.
pub const fn holds_addresses(image: &Image) -> bool {
    image.metadata.base >= FIXED
}

/// Whether code of `image` may add a register to the address of a global: an executable linked at a
/// fixed address, or any 32-bit code, whose operands the loader corrects when it moves the image.
pub fn is_fixed(image: &Image) -> bool {
    holds_addresses(image) && (image.metadata.kind == Kind::Elf || image.metadata.i386)
}

/// Whether `instruction` names a global by an absolute operand, perhaps with an index, and not a
/// small number such as `[0x10]`.
pub fn names_global(instruction: &Instruction) -> bool {
    memory_operand(instruction).is_some()
        && instruction.memory_base() == Register::None
        && instruction.memory_displacement64() >= FIXED
        && !matches!(instruction.segment_prefix(), Register::FS | Register::GS)
}

/// The memory operand of `instruction`.
fn memory_operand(instruction: &Instruction) -> Option<u32> {
    (0..instruction.op_count()).find(|&index| instruction.op_kind(index) == OpKind::Memory)
}

/// What `instruction` does with its memory operand.
fn operand_access(instruction: &Instruction, operand: u32) -> Access {
    if instruction.mnemonic() == Mnemonic::Lea {
        return Access::Address;
    }
    match InstructionInfoFactory::new().info(instruction).op_access(operand) {
        OpAccess::Write | OpAccess::CondWrite => Access::Write,
        OpAccess::ReadWrite | OpAccess::ReadCondWrite => Access::ReadWrite,
        OpAccess::None | OpAccess::NoMemAccess => Access::Address,
        _ => Access::Read,
    }
}

/// The global array `instruction` reads or writes an element of: the 32-bit displacement next to a
/// base or an index register.
fn array_address(instruction: &Instruction) -> Option<u64> {
    let base = instruction.memory_base().full_register();
    let register = base != Register::None || instruction.memory_index() != Register::None;
    (memory_operand(instruction).is_some()
        && register
        && !instruction.is_ip_rel_memory_operand()
        && base != Register::RSP
        && instruction.memory_displ_size() >= 4
        && !matches!(instruction.segment_prefix(), Register::FS | Register::GS))
    .then(|| u64::from(instruction.memory_displacement32()))
}

/// The address among the sorted `targets` that `instruction` names, and what it does with it.
pub fn reference(image: &Image, instruction: &Instruction, targets: &[u64]) -> Option<(u64, Access)> {
    if let Some(address) = named_address(instruction, targets) {
        let operand = memory_operand(instruction).filter(|_| crate::scan::memory_address(instruction) == Some(address));
        return Some((address, operand.map_or(Access::Address, |operand| operand_access(instruction, operand))));
    }
    let address = array_address(instruction).filter(|address| targets.binary_search(address).is_ok())?;
    let operand = memory_operand(instruction).filter(|_| is_fixed(image))?;
    Some((address, operand_access(instruction, operand)))
}

/// `3 hits: 1 read, 2 write`: how many of `accesses` are of each kind.
pub fn summary(accesses: &[Access]) -> String {
    let parts: Vec<String> = Access::ALL
        .into_iter()
        .map(|kind| (accesses.iter().filter(|&&access| access == kind).count(), kind))
        .filter(|&(count, _)| count > 0)
        .map(|(count, kind)| format!("{count} {}", kind.name()))
        .collect();
    if parts.is_empty() { String::new() } else { format!(": {}", parts.join(", ")) }
}

#[cfg(test)]
mod tests {
    use super::{Access, reference, summary};
    use crate::image::Image;
    use crate::image_format::Metadata;

    fn image(base: u64) -> Image {
        Image {
            data: Vec::new(),
            segments: Vec::new(),
            functions: Vec::new(),
            pointers: Vec::new(),
            imports: Vec::new(),
            symbols: Vec::new(),
            metadata: Metadata { base, ..Metadata::default() },
        }
    }

    fn named(base: u64, bytes: &[u8]) -> Option<(u64, Access)> {
        let mut found = None;
        crate::scan::decode(bytes, 0x20_1200, |instruction| {
            found.get_or_insert_with(|| reference(&image(base), instruction, &[0x20_226c]));
        });
        found.flatten()
    }

    #[test]
    fn absolute_operands_of_x86_64_code_name_the_global_and_say_what_they_do_with_it() {
        let hit = |access| Some((0x20_226c, access));
        let counter = [0x6c, 0x22, 0x20, 0x00];
        let with = |head: &[u8], tail: &[u8]| [head, &counter, tail].concat();
        // mov ecx, [counter]; mov dword [counter], 5; add dword [counter], 1; lea rcx, [counter].
        assert_eq!(named(0x20_0000, &with(&[0x8b, 0x0c, 0x25], &[])), hit(Access::Read));
        assert_eq!(named(0x20_0000, &with(&[0xc7, 0x04, 0x25], &[5, 0, 0, 0])), hit(Access::Write));
        assert_eq!(named(0x20_0000, &with(&[0x83, 0x04, 0x25], &[1])), hit(Access::ReadWrite));
        assert_eq!(named(0x20_0000, &with(&[0x48, 0x8d, 0x0c, 0x25], &[])), hit(Access::Address));
        // movabs al, [counter] and movabs [counter], eax.
        assert_eq!(named(0x20_0000, &with(&[0xa0], &[0; 4])), hit(Access::Read));
        assert_eq!(named(0x20_0000, &with(&[0xa3], &[0; 4])), hit(Access::Write));
        // mov ecx, gs:[counter] is no global.
        assert_eq!(named(0x20_0000, &with(&[0x65, 0x8b, 0x0c, 0x25], &[])), None);
    }

    #[test]
    fn an_element_of_a_global_array_counts_only_in_code_linked_at_a_fixed_address() {
        // mov ecx, [rdi*4 + counter]; mov [rbx + counter], ecx.
        let load = [0x8b, 0x0c, 0xbd, 0x6c, 0x22, 0x20, 0x00];
        let store = [0x89, 0x8b, 0x6c, 0x22, 0x20, 0x00];
        assert_eq!(named(0x20_0000, &load), Some((0x20_226c, Access::Read)));
        assert_eq!(named(0x20_0000, &store), Some((0x20_226c, Access::Write)));
        // In a movable image the same displacement is the offset of a field.
        assert_eq!(named(0, &store), None);
        assert_eq!(summary(&[Access::Write, Access::Read, Access::Write]), ": 1 read, 2 write");
    }
}
