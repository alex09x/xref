/*
 * xref — Ultra blazing fast cross-references of an x86-64 ELF binary
 * Copyright (c) 2026 Alexander Panasenko
 *
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Relative jump tables (`lea rT,[rip+T]; movsxd rX,dword ptr [rT+rI*4]`) of a function and the
//! table indices an address belongs to: a Rust `match` arm, e.g. an error enum variant. Code linked
//! at a fixed address names the table itself: `movsxd rX,[rI*4+T]; lea rX,[rX+T]; jmp rX`, or
//! `jmp [rI*8+T]` over whole addresses.

use std::collections::HashMap;
use std::ops::Range;

use iced_x86::{FlowControl, Instruction, Mnemonic, OpKind, Register};

use crate::image::Image;
use crate::scan::decode;

/// What the entries of a table hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Entry {
    /// The distance of the arm from the table, 4 bytes.
    Distance,
    /// The arm's address, in this many bytes.
    Address(u64),
}

pub struct Table {
    pub dispatch: u64,
    pub base: u64,
    /// Arm address of every index.
    pub arms: Vec<u64>,
    /// Whether a range check before the dispatch gave the entry count and every entry was read.
    pub bounded: bool,
}

/// The jump tables dispatched inside `function`. Entries are read while their target stays in it,
/// up to the dispatch's range check (`cmp idx, 4; ja default` allows 5) and never into the next
/// address the function names RIP-relative: adjacent tables of one `match` point into the same
/// function, so the target test alone runs from one table into the next.
pub fn tables(image: &Image, function: &Range<u64>) -> Vec<Table> {
    let Some(bytes) = image.code(function) else { return Vec::new() };
    let mut leas: HashMap<Register, u64> = HashMap::new();
    // Registers checked by `cmp r, imm` + an unsigned jump: how many indices pass, and the
    // instruction count at the check. A check counts only for a dispatch close after it in the
    // same straight-line run, so one from another block cannot cut a later table.
    let mut bounds: HashMap<Register, (u64, usize)> = HashMap::new();
    let mut compared: Option<(Register, u64)> = None;
    let mut named: Vec<u64> = Vec::new();
    let mut dispatches: Vec<Dispatch> = Vec::new();
    let mut by_address = ByAddress { fixed: crate::data_access::is_fixed(image), loaded: HashMap::new() };
    let mut count = 0usize;
    decode(bytes, function.start, |instruction| {
        count += 1;
        named.extend(crate::scan::memory_address(instruction));
        named.extend(by_address.names(instruction));
        dispatches.extend(by_address.step(instruction, |index| {
            bounds.get(&index).filter(|(_, at)| count - at <= CHECK_WINDOW).map(|(bound, _)| *bound)
        }));
        if matches!(
            instruction.flow_control(),
            FlowControl::Call
                | FlowControl::IndirectCall
                | FlowControl::Return
                | FlowControl::UnconditionalBranch
                | FlowControl::IndirectBranch
                | FlowControl::Interrupt
        ) {
            // A call clobbers the checked register; after a jump or return the next instruction
            // starts a block reached some other way.
            bounds.clear();
        }
        let checked = compared.take();
        match instruction.mnemonic() {
            Mnemonic::Cmp if instruction.op0_kind() == OpKind::Register => {
                compared = immediate(instruction, 1).map(|v| (instruction.op0_register().full_register(), v));
            }
            Mnemonic::Ja | Mnemonic::Jbe | Mnemonic::Jae | Mnemonic::Jb => {
                if let Some((register, limit)) = checked {
                    let inclusive = matches!(instruction.mnemonic(), Mnemonic::Ja | Mnemonic::Jbe);
                    bounds.insert(register, (if inclusive { limit.saturating_add(1) } else { limit }, count));
                }
            }
            Mnemonic::Lea if instruction.is_ip_rel_memory_operand() => {
                let register = instruction.op0_register().full_register();
                leas.insert(register, instruction.ip_rel_memory_address());
                bounds.remove(&register);
            }
            Mnemonic::Movsxd
                if instruction.memory_index_scale() == 4
                    && leas.contains_key(&instruction.memory_base().full_register()) =>
            {
                let base = leas[&instruction.memory_base().full_register()];
                let bound = bounds
                    .get(&instruction.memory_index().full_register())
                    .filter(|(_, at)| count - at <= CHECK_WINDOW)
                    .map(|(bound, _)| *bound);
                dispatches.push(Dispatch { ip: instruction.ip(), table: base, bound, entry: Entry::Distance });
            }
            Mnemonic::Mov | Mnemonic::Movzx
                if instruction.op0_kind() == OpKind::Register && instruction.op1_kind() == OpKind::Register =>
            {
                // `mov ecx, eax` or `movzx eax, al` after the check carries it.
                let bound = bounds.get(&instruction.op1_register().full_register()).copied();
                let register = instruction.op0_register().full_register();
                match bound {
                    Some(bound) => bounds.insert(register, bound),
                    None => bounds.remove(&register),
                };
            }
            Mnemonic::Test | Mnemonic::Push => {}
            _ if instruction.op0_kind() == OpKind::Register => {
                bounds.remove(&instruction.op0_register().full_register());
            }
            _ => {}
        }
    });
    dispatches
        .into_iter()
        .map(|dispatch| {
            let next = named.iter().copied().filter(|&at| at > dispatch.table).min();
            dispatch.read(image, function, next)
        })
        .collect()
}

/// The jump through a table: where, its address, how many entries its range check allows.
#[derive(Clone, Copy, Debug)]
struct Dispatch {
    ip: u64,
    table: u64,
    bound: Option<u64>,
    entry: Entry,
}

impl Dispatch {
    /// The table with its arms, up to `next`, the next address the function names.
    fn read(self, image: &Image, function: &Range<u64>, next: Option<u64>) -> Table {
        let Self { ip, table, bound, entry } = self;
        let width = if let Entry::Address(width) = entry { width } else { 4 };
        let room = next.map_or(MAX_ENTRIES, |next| (next - table) / width);
        let count = bound.unwrap_or(MAX_ENTRIES).min(room).min(MAX_ENTRIES);
        let arms = (0..count)
            .map_while(|index| {
                let at = table + index * width;
                let arm = match entry {
                    Entry::Address(8) => image.read_u64(at)?,
                    Entry::Address(_) => u64::from(image.read_u32(at)?),
                    Entry::Distance => table.checked_add_signed(i64::from(image.read_u32(at)?.cast_signed()))?,
                };
                function.contains(&arm).then_some(arm)
            })
            .collect::<Vec<u64>>();
        let bounded = bound.is_some_and(|bound| u64::try_from(arms.len()).is_ok_and(|n| n == bound));
        Table { dispatch: ip, base: table, arms, bounded }
    }
}

/// Follows the tables that code linked at a fixed address names by a displacement.
struct ByAddress {
    fixed: bool,
    /// The register holding an entry of a table, until the table's address is added to it.
    loaded: HashMap<Register, Dispatch>,
}

impl ByAddress {
    /// The array or table `instruction` names by its address with an index: another one ends there.
    fn names(&self, instruction: &Instruction) -> Option<u64> {
        (self.fixed && instruction.memory_index() != Register::None && crate::data_access::names_global(instruction))
            .then(|| u64::from(instruction.memory_displacement32()))
    }

    /// The dispatch `instruction` completes; `bound` gives how many indices of a register pass
    /// its range check.
    fn step(&mut self, instruction: &Instruction, bound: impl Fn(Register) -> Option<u64>) -> Option<Dispatch> {
        if !self.fixed {
            return None;
        }
        let displacement = u64::from(instruction.memory_displacement32());
        let indexed = (0..instruction.op_count()).any(|index| instruction.op_kind(index) == OpKind::Memory)
            && instruction.memory_base() == Register::None
            && instruction.memory_index() != Register::None;
        let scale = u64::from(instruction.memory_index_scale());
        let found = |entry| {
            let bound = bound(instruction.memory_index().full_register());
            Dispatch { ip: instruction.ip(), table: displacement, bound, entry }
        };
        let written = (instruction.op0_kind() == OpKind::Register).then(|| instruction.op0_register().full_register());
        // `lea rX, [rX+T]` or `add rX, T` after `movsxd rX, [rI*4+T]`.
        let added = match instruction.mnemonic() {
            Mnemonic::Lea if instruction.memory_index() == Register::None => {
                Some((instruction.memory_base().full_register(), displacement))
            }
            Mnemonic::Add => written.zip(immediate(instruction, 1)),
            _ => None,
        };
        let complete = added
            .and_then(|(register, table)| self.loaded.get(&register).filter(|entry| entry.table == table))
            .copied();
        if let Some(register) = written {
            self.loaded.remove(&register);
            if indexed && scale == 4 && instruction.mnemonic() == Mnemonic::Movsxd {
                self.loaded.insert(register, found(Entry::Distance));
            }
        }
        // The next instruction belongs to another block, or a call changed the registers.
        if instruction.flow_control() != FlowControl::Next {
            self.loaded.clear();
        }
        // `jmp [rI*8+T]`.
        if indexed && instruction.flow_control() == FlowControl::IndirectBranch && [4, 8].contains(&scale) {
            return Some(found(Entry::Address(scale)));
        }
        complete
    }
}

const MAX_ENTRIES: u64 = 8192;

/// Instructions between a range check and its dispatch: `cmp; ja; [mov; cdqe;] lea; movsxd` is
/// a handful, so a check further back belongs to other code.
const CHECK_WINDOW: usize = 12;

/// Operand `index` as an immediate, if it is one.
fn immediate(instruction: &Instruction, index: u32) -> Option<u64> {
    matches!(
        instruction.op_kind(index),
        OpKind::Immediate8
            | OpKind::Immediate16
            | OpKind::Immediate32
            | OpKind::Immediate8to16
            | OpKind::Immediate8to32
            | OpKind::Immediate8to64
            | OpKind::Immediate32to64
    )
    .then(|| instruction.immediate(index))
}

/// Indices whose arm is the closest one at or before `addr` (shared arms give several).
pub fn arm_indices(arms: &[u64], addr: u64) -> Vec<usize> {
    let Some(arm) = arms.iter().copied().filter(|arm| *arm <= addr).max() else { return Vec::new() };
    arms.iter().enumerate().filter(|(_, candidate)| **candidate == arm).map(|(index, _)| index).collect()
}

#[cfg(test)]
mod tests {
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
            found.iter().map(|table| (table.dispatch, table.base, table.arms.clone(), table.bounded)).collect();
        assert_eq!(
            seen,
            [
                (0x40_1007, 0x40_1200, vec![0x40_1030, 0x40_1038, 0x40_1040], true),
                (0x40_101d, 0x40_1210, vec![0x40_1040, 0x40_1048], true),
            ]
        );
    }

    #[test]
    fn an_address_belongs_to_the_closest_preceding_arm() {
        let arms = [0x100, 0x180, 0x140, 0x180];
        assert_eq!(arm_indices(&arms, 0x185), [1, 3]);
        assert_eq!(arm_indices(&arms, 0x17f), [2]);
        assert_eq!(arm_indices(&arms, 0xff), Vec::<usize>::new());
    }
}
