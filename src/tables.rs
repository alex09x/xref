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

use std::collections::{BTreeSet, HashMap, HashSet};
use std::ops::Range;

use iced_x86::{FlowControl, Instruction, InstructionInfoFactory, Mnemonic, OpAccess, OpKind, Register, UsedRegister};

use crate::image::Image;
use crate::scan::decode;

mod by_address;
mod by_distance;
mod checks;
use by_address::ByAddress;
use by_distance::{ByDistance, Loaded};
use checks::Checks;

/// What the entries of a table hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Entry {
    /// The distance of the arm from the table, 4 bytes.
    Distance,
    /// The distance of the arm from this address, 4 bytes: from the global offset table of a 32-bit ELF file.
    From(u64),
    /// The arm's address, in this many bytes.
    Address(u64),
}

pub struct Table {
    /// The load from the table.
    pub dispatch: u64,
    /// The register that has the index multiplied already, and by how much, when the load names one.
    pub multiplied: Option<(Register, u64)>,
    /// The instructions that only bring the entry from the load to the jump.
    pub carriers: Vec<u64>,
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

    /// Whether the instruction at `ip` loads the entry that a jump takes. A load that no jump takes reads a table of
    /// numbers.
    pub const fn loads_at(&self, ip: u64) -> bool {
        self.dispatch == ip && self.jump.is_some()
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
    let mut listing: Vec<Instruction> = Vec::new();
    decode(bytes, function.start, |instruction| listing.push(*instruction));
    if !crate::i386::pic::asks(image, &listing) {
        let read = |known: &[Table]| {
            let how = (crate::data_access::is_fixed(image), &HashMap::new());
            read_listing(image, function, (exits, known), how, &listing)
        };
        let mut found = read(&[]);
        let jumps = listing.iter().filter(|instruction| instruction.flow_control() == FlowControl::IndirectBranch);
        if jumps.count() < 2 {
            return found;
        }
        // The arms of one table go on with the address of it, and the next `switch` in a loop can take that.
        for _ in 0..ROUNDS {
            let more = read(&found);
            let same = |(one, other): (&Table, &Table)| (one.dispatch, one.base) == (other.dispatch, other.base);
            let done = more.len() == found.len() && more.iter().zip(&found).all(same);
            found = more;
            if done {
                break;
            }
        }
        return found;
    }
    // The addresses in the arms of a table are known when the table is.
    let mut found: Vec<Table> = Vec::new();
    loop {
        let mut placed = listing.clone();
        let sums = crate::i386::pic::canonical(image, &mut placed, &found);
        let more = read_listing(image, function, (exits, &[]), (true, &sums), &placed);
        if more.len() <= found.len() {
            return found;
        }
        found = more;
    }
}

/// How often the tables of a function are read again with the arms that are known.
const ROUNDS: usize = 3;

/// The jump tables in `listing`, the code of `function`; it can name them by a displacement when it is `fixed`. `sums`
/// has the addresses that single instructions add an entry to, and `known` the tables that were found before.
fn read_listing(
    image: &Image,
    function: &Range<u64>,
    (exits, known): (bool, &[Table]),
    (fixed, sums): (bool, &HashMap<u64, u64>),
    listing: &[Instruction],
) -> Vec<Table> {
    let mut named: Vec<u64> = Vec::new();
    let mut carriers: Vec<(usize, u64)> = Vec::new();
    let mut dispatches: Vec<Dispatch> = Vec::new();
    let mut by_address = ByAddress::new(fixed, if image.metadata.i386 { 4 } else { 8 }, sums);
    let (mut by_distance, mut checks, mut loaded) = (ByDistance::default(), Checks::default(), Loaded::default());
    // What is loaded in front of a jump forward, for the code there: a loop can start in its middle.
    let mut ahead: HashMap<u64, Vec<(Loaded, by_address::Entries)>> = HashMap::new();
    // The registers that the code since the last such jump has changed: it goes on to the same place.
    let mut changed: HashSet<Register> = HashSet::new();
    // The addresses in the registers at the jumps forward to a place, and whether the code goes on to the next one.
    let mut addresses: HashMap<u64, HashMap<Register, u64>> = HashMap::new();
    let mut goes_on = true;
    // The loops: the place where each starts and the last jump back to it.
    let mut loops: HashMap<u64, usize> = HashMap::new();
    let mut factory = InstructionInfoFactory::new();
    for (at, instruction) in listing.iter().enumerate() {
        if let Some(target) = crate::scan::branch_target(instruction).filter(|&target| target <= instruction.ip()) {
            loops.insert(target, at);
        }
    }
    for (at, instruction) in listing.iter().enumerate() {
        if let Some(&last) = loops.get(&instruction.ip()) {
            let mut writes = |ins: &Instruction, register: Register| {
                let calls = matches!(ins.flow_control(), FlowControl::Call | FlowControl::IndirectCall);
                let writes = |used: &UsedRegister| {
                    used.register().full_register() == register
                        && !matches!(used.access(), OpAccess::None | OpAccess::Read | OpAccess::CondRead)
                };
                calls && !is_kept_by_calls(register) || factory.info(ins).used_registers().iter().any(writes)
            };
            checks.enter_loop(&mut |register| listing[at..=last].iter().any(|ins| writes(ins, register)));
        }
        if let Some(addresses) = addresses.remove(&instruction.ip()) {
            by_distance.enter(addresses, goes_on);
        }
        goes_on = matches!(
            instruction.flow_control(),
            FlowControl::Next | FlowControl::ConditionalBranch | FlowControl::Call | FlowControl::IndirectCall
        );
        let arms = known.iter().filter(|table| table.jump == Some(instruction.ip())).flat_map(|table| &table.arms);
        for &target in arms.chain(&crate::scan::branch_target(instruction)).filter(|&&to| to > instruction.ip()) {
            let known = addresses.entry(target).or_default();
            for (register, address) in by_distance.addresses() {
                known.entry(register).or_insert(address);
            }
        }
        for (entries, addresses) in ahead.remove(&instruction.ip()).into_iter().flatten() {
            loaded.enter(&entries, &changed);
            by_address.enter(addresses, &changed);
        }
        if matches!(instruction.flow_control(), FlowControl::UnconditionalBranch | FlowControl::Return) {
            changed.clear();
        } else if instruction.op0_kind() == OpKind::Register && !by_distance::reads_only(instruction) {
            changed.insert(instruction.op0_register().full_register());
        }
        if instruction.flow_control() == FlowControl::UnconditionalBranch
            && let Some(target) = crate::scan::branch_target(instruction).filter(|&target| target > instruction.ip())
        {
            ahead.entry(target).or_default().push((loaded.clone(), by_address.leave()));
        }
        let before = dispatches.len();
        named.extend(crate::scan::memory_address(instruction));
        named.extend(by_address.names(instruction));
        let direct = by_address.direct(instruction, &checks);
        dispatches.extend(by_address.step(instruction, &checks).or(direct));
        carriers.extend(by_address.taken.drain(..).map(|ip| (before, ip)));
        if instruction.flow_control() == FlowControl::IndirectBranch {
            // `jmp [rI*8+T]` loads and jumps at once.
            let last = dispatches.len().checked_sub(1).filter(|&last| dispatches[last].ip == instruction.ip());
            if let Some(dispatch) = last.or_else(|| loaded.taken_by(instruction)) {
                dispatches[dispatch].jump = Some(instruction.ip());
            }
        }
        dispatches.extend(by_distance.step(instruction, &checks));
        checks.step(instruction);
        loaded.step(instruction, (dispatches.len() > before).then_some(before));
        if dispatches.len() == before {
            carriers.extend(loaded.written_by(instruction).map(|dispatch| (dispatch, instruction.ip())));
        }
    }
    if dispatches.is_empty() {
        return Vec::new();
    }
    // An entry past the end of a table often leads into the middle of an instruction.
    let starts: Vec<u64> = listing.iter().map(Instruction::ip).collect();
    let read = |(number, dispatch): (usize, Dispatch)| {
        let next = named.iter().copied().filter(|&at| at > dispatch.table).min();
        let mut table = dispatch.read(image, (function, &starts), next, exits);
        // An entry that no jump takes is a value like any other.
        let own = carriers.iter().filter(|(of, _)| *of == number && dispatch.jump.is_some());
        table.carriers = own.map(|&(_, ip)| ip).collect();
        // `mov rax, [rcx*8+T]; jmp rax` calls through a table of functions too.
        let apart = dispatch.entry != Entry::Distance && table.jump != Some(dispatch.ip);
        (!apart || table.arms.iter().any(|arm| function.contains(arm))).then_some(table)
    };
    dispatches.into_iter().enumerate().filter_map(read).collect()
}

/// The arm of an index that the code never has: a compiler lets such an entry point behind the function.
pub const NOWHERE: u64 = u64::MAX;

/// Whether `ins` moves the stack pointer or the frame pointer `base`.
fn moves(ins: &Instruction, base: Register) -> bool {
    let named = ins.op0_kind() == OpKind::Register
        && ins.op0_register().full_register() == base
        && !by_distance::reads_only(ins);
    let swaps = ins.mnemonic() == Mnemonic::Xchg && ins.op1_register().full_register() == base;
    let implied = match ins.mnemonic() {
        Mnemonic::Leave => true,
        Mnemonic::Push | Mnemonic::Pop => base == Register::RSP,
        _ => false,
    };
    named || swaps || implied
}

/// Whether a function gives `register` back as it was, in every convention.
fn is_kept_by_calls(register: Register) -> bool {
    use Register::{R12, R13, R14, R15, RBP, RBX, RDI, RSI};
    matches!(register, RBX | RBP | R12 | R13 | R14 | R15) || crate::abi::ptr() == 4 && matches!(register, RSI | RDI)
}

/// The jump through a table: where, its address, how many entries its range check allows.
#[derive(Clone, Copy, Debug)]
struct Dispatch {
    ip: u64,
    jump: Option<u64>,
    table: u64,
    /// How many bytes stand from one entry to the next.
    stride: u64,
    bound: Option<u64>,
    /// The bits that the number of an entry can have.
    mask: u64,
    entry: Entry,
    multiplied: Option<(Register, u64)>,
}

impl Dispatch {
    /// The table with its arms, each one of the instructions of the function, which start at `starts`,
    /// or with `exits` other code too, up to `next`, the next address the function names.
    fn read(self, image: &Image, (function, starts): (&Range<u64>, &[u64]), next: Option<u64>, exits: bool) -> Table {
        let Self { ip, jump, table, stride, bound, mask, entry, multiplied } = self;
        let room = next.map_or(MAX_ENTRIES, |next| (next - table).div_ceil(stride));
        let count = bound.unwrap_or(MAX_ENTRIES).min(room).min(MAX_ENTRIES);
        let begins = |arm: u64| image.function_at(arm).is_some_and(|other| other.start == arm);
        let mut arms = (0..count)
            .map_while(|index| {
                // What stands where the index cannot point is no entry: it goes with one that the mask leaves.
                let at = table + (index & mask) * stride;
                let arm = match entry {
                    Entry::Address(8) => image.read_u64(at)?,
                    Entry::Address(_) => u64::from(image.read_u32(at)?),
                    Entry::Distance => table.checked_add_signed(i64::from(image.read_u32(at)?.cast_signed()))?,
                    Entry::From(base) => base.checked_add_signed(i64::from(image.read_u32(at)?.cast_signed()))?,
                };
                if arm == function.end && (bound.is_none() || !begins(arm)) {
                    return Some(NOWHERE);
                }
                let leaves = exits && bound.is_some() && !function.contains(&arm) && begins(arm);
                (leaves || starts.binary_search(&arm).is_ok()).then_some(arm)
            })
            .collect::<Vec<u64>>();
        // Nothing says that the last of those are entries.
        while bound.is_none() && arms.last() == Some(&NOWHERE) {
            arms.pop();
        }
        let bounded = bound.is_some_and(|bound| u64::try_from(arms.len()).is_ok_and(|n| n == bound));
        Table { dispatch: ip, multiplied, carriers: Vec::new(), jump, base: table, arms, bounded }
    }
}

/// The register that `ins`, a `lea eax, [edx*4]`, multiplies by the size of an entry.
fn multiplies(ins: &Instruction, width: u64) -> Option<Register> {
    let only = ins.mnemonic() == Mnemonic::Lea
        && ins.memory_base() == Register::None
        && ins.memory_displacement64() == 0
        && u64::from(ins.memory_index_scale()) == width;
    (only && ins.memory_index() != Register::None).then(|| ins.memory_index().full_register())
}

const MAX_ENTRIES: u64 = 8192;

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
