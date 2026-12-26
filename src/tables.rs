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

use std::collections::{BTreeSet, HashMap};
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
    /// The load from the table.
    pub dispatch: u64,
    /// The jump that takes the loaded entry: the first indirect one after the load.
    pub jump: Option<u64>,
    pub base: u64,
    /// Arm address of every index.
    pub arms: Vec<u64>,
    /// Whether a range check before the dispatch gave the entry count and every entry was read.
    pub bounded: bool,
}

impl Table {
    /// Whether the instruction at `ip` jumps through this table. A `jmp` close behind the load can be
    /// the end of an arm or a tail call (#470).
    pub fn jumps_at(&self, ip: u64) -> bool {
        self.jump == Some(ip)
    }
}

/// The jump tables dispatched inside `function`. Entries are read while their target stays in it,
/// up to the dispatch's range check (`cmp idx, 4; ja default` allows 5) and never into the next
/// address the function names RIP-relative: adjacent tables of one `match` point into the same
/// function, so the target test alone runs from one table into the next.
pub fn tables(image: &Image, function: &Range<u64>) -> Vec<Table> {
    read_tables(image, function, false)
}

/// The jump tables of `function` with the arms that leave it too, as a compiler places code that
/// rarely runs. Only a range check says that such an entry is one of the table.
pub fn tables_with_exits(image: &Image, function: &Range<u64>) -> Vec<Table> {
    read_tables(image, function, true)
}

/// The arms of `tables` that are places in `function`.
pub fn arms_within(tables: &[Table], function: &Range<u64>) -> BTreeSet<u64> {
    tables.iter().flat_map(|table| &table.arms).copied().filter(|arm| function.contains(arm)).collect()
}

fn read_tables(image: &Image, function: &Range<u64>, exits: bool) -> Vec<Table> {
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
    let mut loaded = Loaded::default();
    let mut count = 0usize;
    decode(bytes, function.start, |instruction| {
        count += 1;
        let known = dispatches.len();
        named.extend(crate::scan::memory_address(instruction));
        named.extend(by_address.names(instruction));
        dispatches.extend(by_address.step(instruction, |index| {
            bounds.get(&index).filter(|(_, at)| count - at <= CHECK_WINDOW).map(|(bound, _)| *bound)
        }));
        if instruction.flow_control() == FlowControl::IndirectBranch {
            // `jmp [rI*8+T]` loads and jumps at once.
            let last = dispatches.len().checked_sub(1).filter(|&last| dispatches[last].ip == instruction.ip());
            if let Some(dispatch) = last.or_else(|| loaded.taken_by(instruction)) {
                dispatches[dispatch].jump = Some(instruction.ip());
            }
        }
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
                let ip = instruction.ip();
                dispatches.push(Dispatch { ip, jump: None, table: base, bound, entry: Entry::Distance });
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
        loaded.step(instruction, (dispatches.len() > known).then_some(known));
    });
    if dispatches.is_empty() {
        return Vec::new();
    }
    // An entry past the end of a table often leads into the middle of an instruction.
    let mut starts: Vec<u64> = Vec::with_capacity(count);
    decode(bytes, function.start, |instruction| starts.push(instruction.ip()));
    dispatches
        .into_iter()
        .map(|dispatch| {
            let next = named.iter().copied().filter(|&at| at > dispatch.table).min();
            dispatch.read(image, (function, &starts), next, exits)
        })
        .collect()
}

/// The registers that hold an entry loaded from a table, or a sum with it, up to the end of the
/// straight-line code, each with the number of its dispatch: only a jump to one goes through a table.
#[derive(Default)]
struct Loaded(HashMap<Register, usize>);

impl Loaded {
    fn taken_by(&self, jump: &Instruction) -> Option<usize> {
        let register = (jump.op0_kind() == OpKind::Register).then(|| jump.op0_register().full_register())?;
        self.0.get(&register).copied()
    }

    /// Follows `instruction`, which loads the entry of the dispatch `loads` when it is one.
    fn step(&mut self, instruction: &Instruction, loads: Option<usize>) {
        // Behind a conditional jump the code runs on with what was loaded.
        if !matches!(instruction.flow_control(), FlowControl::Next | FlowControl::ConditionalBranch) {
            self.0.clear();
            return;
        }
        let reads_only = [Mnemonic::Cmp, Mnemonic::Test, Mnemonic::Push, Mnemonic::Bt];
        if instruction.op0_kind() != OpKind::Register || reads_only.contains(&instruction.mnemonic()) {
            return;
        }
        let written = instruction.op0_register().full_register();
        let held = |register: Register| self.0.get(&register.full_register()).copied();
        let kept = match instruction.mnemonic() {
            Mnemonic::Add if instruction.op1_kind() == OpKind::Register => {
                held(written).or_else(|| held(instruction.op1_register()))
            }
            Mnemonic::Add => held(written),
            Mnemonic::Mov if instruction.op1_kind() == OpKind::Register => held(instruction.op1_register()),
            Mnemonic::Lea => held(instruction.memory_base()).or_else(|| held(instruction.memory_index())),
            _ => None,
        };
        match loads.or(kept) {
            Some(dispatch) => self.0.insert(written, dispatch),
            None => self.0.remove(&written),
        };
    }
}

/// The jump through a table: where, its address, how many entries its range check allows.
#[derive(Clone, Copy, Debug)]
struct Dispatch {
    ip: u64,
    jump: Option<u64>,
    table: u64,
    bound: Option<u64>,
    entry: Entry,
}

impl Dispatch {
    /// The table with its arms, each one of the instructions of the function, which start at `starts`,
    /// or with `exits` other code too, up to `next`, the next address the function names.
    fn read(self, image: &Image, (function, starts): (&Range<u64>, &[u64]), next: Option<u64>, exits: bool) -> Table {
        let Self { ip, jump, table, bound, entry } = self;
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
                let leaves = exits
                    && bound.is_some()
                    && !function.contains(&arm)
                    && image.function_at(arm).is_some_and(|other| other.start == arm);
                (leaves || starts.binary_search(&arm).is_ok()).then_some(arm)
            })
            .collect::<Vec<u64>>();
        let bounded = bound.is_some_and(|bound| u64::try_from(arms.len()).is_ok_and(|n| n == bound));
        Table { dispatch: ip, jump, base: table, arms, bounded }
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
            Dispatch { ip: instruction.ip(), jump: None, table: displacement, bound, entry }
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
#[path = "tables_tests.rs"]
mod tests;
