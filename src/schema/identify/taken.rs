/*
 * XRef — whether the index a field identifier sets is taken where its code goes
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

use std::collections::{HashSet, VecDeque};
use std::ops::Range;

use iced_x86::{
    ConditionCode, FlowControl, Instruction, InstructionInfoFactory, Mnemonic, OpAccess, OpKind, Register, UsedMemory,
};

/// Instructions followed from where a run goes, on all its ways together, to a use of its index.
const JOIN: usize = 32;

/// The bits of its full register that `register` names.
fn held(register: Register) -> Range<usize> {
    if matches!(register, Register::AH | Register::CH | Register::DH | Register::BH) {
        8..16
    } else {
        0..register.size() * 8
    }
}

/// The bits of its full register a write of `register` changes: a 32-bit write clears the upper
/// half too.
fn changed(register: Register) -> Range<usize> {
    if register.is_gpr32() { 0..64 } else { held(register) }
}

const fn overlap(one: &Range<usize>, other: &Range<usize>) -> bool {
    one.start < other.end && other.start < one.end
}

/// Whether a write of `written` changes the number held in `index`.
pub fn clobbers(written: Register, index: Register) -> bool {
    written.full_register() == index.full_register() && overlap(&changed(written), &held(index))
}

fn signed(count: usize) -> i64 {
    i64::try_from(count).unwrap_or(i64::MAX)
}

fn is_call(ins: &Instruction) -> bool {
    matches!(ins.flow_control(), FlowControl::Call | FlowControl::IndirectCall)
}

/// Memory a run stores its index to: `[base + displacement]`, as many bytes as the value needs.
#[derive(Clone, Copy)]
struct Slot {
    base: Register,
    displacement: i64,
    bytes: i64,
}

impl Slot {
    /// Whether the slot is in the function's own frame, gone once it returns: off the stack
    /// pointer, or below a frame pointer. Anything else is memory the caller handed over, such
    /// as the place a result is returned in.
    fn local(self) -> bool {
        self.base == Register::RSP || (self.base == Register::RBP && self.displacement < 0)
    }

    /// Whether `used` reads the whole value from the slot's start.
    fn read_by(self, used: &UsedMemory) -> bool {
        let reads = matches!(
            used.access(),
            OpAccess::Read | OpAccess::CondRead | OpAccess::ReadWrite | OpAccess::ReadCondWrite
        );
        reads
            && used.base() == self.base
            && used.index() == Register::None
            && used.displacement().cast_signed() == self.displacement
            && signed(used.memory_size().size()) >= self.bytes
    }

    /// Whether `used` may write any byte of the slot.
    fn written_by(self, used: &UsedMemory) -> bool {
        let writes = matches!(
            used.access(),
            OpAccess::Write | OpAccess::CondWrite | OpAccess::ReadWrite | OpAccess::ReadCondWrite
        );
        let start = used.displacement().cast_signed();
        let end = start.saturating_add(signed(used.memory_size().size()));
        let over = used.index() != Register::None
            || (start < self.displacement.saturating_add(self.bytes) && self.displacement < end);
        writes && used.base() == self.base && over
    }

    /// Whether `ins` leaves the slot where it was holding what it held: no write over it, and
    /// none to its base register.
    fn kept_by(self, ins: &Instruction, factory: &mut InstructionInfoFactory) -> bool {
        let info = factory.info(ins);
        let rebased = info.used_registers().iter().any(|used| {
            let writes = matches!(
                used.access(),
                OpAccess::Write | OpAccess::CondWrite | OpAccess::ReadWrite | OpAccess::ReadCondWrite
            );
            writes && used.register().full_register() == self.base.full_register()
        });
        !rebased && !info.used_memory().iter().any(|used| self.written_by(used))
    }
}

/// Where an index lives: the register it is set in and the memory the run stores it to.
struct Index {
    register: Register,
    /// The bits of the register the value needs.
    bits: Range<usize>,
    slot: Option<Slot>,
}

impl Index {
    /// Whether a read of `register` sees the whole value.
    fn seen_in(&self, register: Register) -> bool {
        let read = held(register);
        register.full_register() == self.register.full_register()
            && read.start <= self.bits.start
            && read.end >= self.bits.end
    }
}

/// Which of the places of an index are still holding it on one way.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Alive {
    register: bool,
    slot: bool,
}

/// Whether `ins` surely reads the index from a place that still holds it. A place it may
/// overwrite is given up in `alive`, and so is a slot whose base register it changes. A
/// conditional move into the register counts as made, and one from it as not made: whether it
/// is made is not worked out, and an index is better missed than taken from a way that may
/// never run. A bit test sees one bit of a register, not the number in it.
fn touch(ins: &Instruction, index: &Index, alive: &mut Alive, factory: &mut InstructionInfoFactory) -> bool {
    // A conditional move reads its destination and a register source only to move one into the
    // other; the registers of a memory source are read either way.
    let cmov = ins.condition_code() != ConditionCode::None && ins.flow_control() == FlowControl::Next;
    let bit = matches!(ins.mnemonic(), Mnemonic::Bt | Mnemonic::Bts | Mnemonic::Btr | Mnemonic::Btc);
    let seen = |register: Register| {
        let moved = cmov && (0..2).any(|op| ins.op_kind(op) == OpKind::Register && ins.op_register(op) == register);
        !bit && !moved && index.seen_in(register)
    };
    let info = factory.info(ins);
    let mut written = false;
    for used in info.used_registers() {
        let register = used.register();
        match used.access() {
            OpAccess::Read | OpAccess::ReadWrite | OpAccess::ReadCondWrite if alive.register && seen(register) => {
                return true;
            }
            OpAccess::Write | OpAccess::CondWrite | OpAccess::ReadWrite | OpAccess::ReadCondWrite => {
                written |= clobbers(register, index.register);
            }
            _ => {}
        }
    }
    if let Some(slot) = index.slot.filter(|_| alive.slot) {
        if !bit && info.used_memory().iter().any(|used| slot.read_by(used)) {
            return true;
        }
        alive.slot = slot.kept_by(ins, factory);
    }
    alive.register &= !written;
    false
}

/// The slot the run stores the index to after it sets it (`after`), when the run leaves it
/// holding the index where it goes. The register stored must begin where the index does, so that
/// the slot's first byte holds the index's lowest.
fn slot(after: &[Instruction], index: &Index, factory: &mut InstructionInfoFactory) -> Option<Slot> {
    let at = after.iter().rposition(|ins| {
        ins.op0_kind() == OpKind::Memory
            && ins.op1_kind() == OpKind::Register
            && ins.mnemonic() == Mnemonic::Mov
            && index.seen_in(ins.op1_register())
            && held(ins.op1_register()).start == index.bits.start
    })?;
    let stored = &after[at];
    if stored.memory_index() != Register::None {
        return None;
    }
    let bytes = signed(index.bits.len().div_ceil(8));
    let slot = Slot { base: stored.memory_base(), displacement: stored.memory_displacement64().cast_signed(), bytes };
    after[at + 1..].iter().all(|ins| slot.kept_by(ins, factory)).then_some(slot)
}

/// Whether the index `run` sets at `set` in `register` (`value`) is taken where the run goes
/// (`end`, its jump or its return): read on some way from there, within the function and before
/// any call, from the register or from memory the run stored it to, before anything writes that
/// place. A return hands it back in `rax` or `rdx`, or in memory the caller handed over, and
/// never in the function's own frame. A jump to another function passes it on, and a block that
/// writes it first on every way throws it away. Names that end alike share the compare of that
/// end, which sets `__ignore` on the way taken by a key that differs: the index is taken on the
/// other. The ways are followed side by side, so a long one does not use up the search before a
/// short one is looked at.
pub fn taken(
    listing: &[Instruction],
    run: &[Instruction],
    set: usize,
    end: &Instruction,
    register: Register,
    value: usize,
    factory: &mut InstructionInfoFactory,
) -> bool {
    let low = held(register).start;
    let width = (usize::BITS - value.leading_zeros()).max(1) as usize;
    let mut index = Index { register, bits: low..low + width, slot: None };
    index.slot = slot(&run[set + 1..], &index, factory);
    let returned = matches!(register.full_register(), Register::RAX | Register::RDX);
    let handed = index.slot.is_some_and(|slot| !slot.local());
    let find = |target: u64| listing.binary_search_by_key(&target, Instruction::ip).ok();
    let start = Alive { register: true, slot: index.slot.is_some() };
    let mut pending: VecDeque<(usize, Alive)> = match end.flow_control() {
        FlowControl::Return => return returned || handed,
        FlowControl::UnconditionalBranch => find(end.near_branch_target()).map(|at| (at, start)).into_iter().collect(),
        _ => VecDeque::new(),
    };
    let mut seen: HashSet<(usize, Alive)> = HashSet::new();
    while let Some((here, mut alive)) = pending.pop_front() {
        let Some(ins) = listing.get(here).filter(|ins| !is_call(ins)) else { continue };
        if !seen.insert((here, alive)) {
            continue;
        }
        if seen.len() > JOIN {
            return false;
        }
        if touch(ins, &index, &mut alive, factory) {
            return true;
        }
        if !alive.register && !alive.slot {
            continue;
        }
        let mut next = |at: Option<usize>| pending.extend(at.map(|at| (at, alive)));
        match ins.flow_control() {
            FlowControl::Return if (returned && alive.register) || (handed && alive.slot) => return true,
            FlowControl::UnconditionalBranch => next(find(ins.near_branch_target())),
            FlowControl::ConditionalBranch => {
                next(find(ins.near_branch_target()));
                next(Some(here + 1));
            }
            FlowControl::Next => next(Some(here + 1)),
            _ => {}
        }
    }
    false
}
