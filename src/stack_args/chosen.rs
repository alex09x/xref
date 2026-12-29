/*
 * XRef — the stack arguments that a function loads through a register
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! `k == 3 ? b : a` of two numbers on the stack takes their addresses, `lea eax, [esp+4]; lea ecx, [esp+12]`,
//! chooses one with `cmove` and loads what is there. The load says what the arguments are. An address that goes
//! anywhere else, to a call or to memory, can belong to a record or to the first of many arguments.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use iced_x86::{FlowControl, Instruction, InstructionInfoFactory, MemorySize, Mnemonic, OpAccess, OpKind, Register};

use super::{Part, Place, scalar, wide};
use crate::stack_pointer::{Code, Track};

/// The places whose addresses a register can hold, and whether the code has loaded something from there.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Held {
    places: BTreeSet<i64>,
    loaded: bool,
}

type Registers = BTreeMap<Register, Held>;

/// What the function does with the addresses.
#[derive(Default)]
struct Uses {
    loads: BTreeMap<i64, HashSet<MemorySize>>,
    /// The places whose addresses go somewhere else.
    gone: BTreeSet<i64>,
}

/// The one register that `ins` copies as a whole, and whether the old value can stay.
fn copied(ins: &Instruction) -> Option<(Register, bool)> {
    let registers = ins.op_count() == 2 && ins.op0_kind() == OpKind::Register && ins.op1_kind() == OpKind::Register;
    let whole = registers && i64::try_from(ins.op1_register().size()).ok() == Some(crate::abi::ptr());
    let chooses = ins.flow_control() == FlowControl::Next && ins.condition_code() != iced_x86::ConditionCode::None;
    let moves = ins.mnemonic() == Mnemonic::Mov || chooses;
    (whole && moves).then(|| (ins.op1_register().full_register(), chooses))
}

fn step(
    factory: &mut InstructionInfoFactory,
    ins: &Instruction,
    place: Option<i64>,
    held: &mut Registers,
    uses: &mut Uses,
) {
    if matches!(ins.flow_control(), FlowControl::Call | FlowControl::IndirectCall) {
        // An address that is still new goes to the callee, and so does each one in a register for arguments.
        let passes = |register: Register| crate::abi::ptr() == 8 && crate::expr::ABI_ARGS.contains(&register);
        held.retain(|register, held| {
            let kept = crate::expr::CALLEE_SAVED.contains(register) || *register == Register::RBP;
            if !kept && (passes(*register) || !held.loaded) {
                uses.gone.extend(&held.places);
            }
            kept
        });
        return;
    }
    let to = ins.op0_register().full_register();
    if let Some(place) = place.filter(|_| ins.mnemonic() == Mnemonic::Lea) {
        held.insert(to, Held { places: BTreeSet::from([place]), loaded: false });
        return;
    }
    if let Some((from, chooses)) = copied(ins) {
        let mut new = held.get(&from).cloned().unwrap_or_default();
        if let Some(old) = held.get(&to).filter(|_| chooses) {
            new.places.extend(&old.places);
            new.loaded &= old.loaded;
        }
        held.insert(to, new);
        return;
    }
    let base = ins.memory_base().full_register();
    let plain = ins.memory_index() == Register::None && crate::stack_pointer::displacement(ins) == 0;
    let info = factory.info(ins);
    let reads = info.used_memory().iter().all(|memory| memory.access() == OpAccess::Read);
    if plain
        && reads
        && ins.mnemonic() != Mnemonic::Lea
        && let Some(held) = held.get_mut(&base)
    {
        held.loaded = true;
        for &place in &held.places {
            uses.loads.entry(place).or_default().insert(ins.memory_size());
        }
    } else if let Some(held) = held.get(&base) {
        uses.gone.extend(&held.places);
    }
    // The registers of the operands themselves: a sum, a store or a push takes the address away.
    let operands = (0..ins.op_count()).filter(|&at| ins.op_kind(at) == OpKind::Register).map(|at| ins.op_register(at));
    for register in operands.chain([ins.memory_index()]).map(Register::full_register) {
        let writes = |access| matches!(access, OpAccess::Write | OpAccess::CondWrite);
        let mut named = info.used_registers().iter().filter(|used| used.register().full_register() == register);
        if named.any(|used| !writes(used.access()))
            && let Some(held) = held.get(&register)
        {
            uses.gone.extend(&held.places);
        }
    }
    for used in info.used_registers() {
        if !matches!(used.access(), OpAccess::Read | OpAccess::CondRead) {
            held.remove(&used.register().full_register());
        }
    }
}

fn joined(mut one: Registers, other: &Registers) -> Registers {
    for (register, held) in other {
        let known = one.entry(*register).or_insert_with(|| Held { loaded: true, ..Held::default() });
        known.places.extend(&held.places);
        known.loaded &= held.loaded;
    }
    one
}

/// The size that the code `code` loads from each place on the stack through its address, when the address goes nowhere
/// else; `places` has the instructions that take one.
pub fn loads(code: Code<'_>, places: &BTreeMap<usize, i64>) -> BTreeMap<i64, MemorySize> {
    if places.is_empty() || code.starts.is_empty() {
        return BTreeMap::new();
    }
    let mut factory = InstructionInfoFactory::new();
    let mut uses = Uses::default();
    let mut entry: Vec<Option<Registers>> = vec![None; code.starts.len()];
    entry[0] = Some(Registers::new());
    let mut work = vec![0];
    while let Some(block) = work.pop() {
        let mut held = entry[block].clone().unwrap_or_default();
        for at in code.block(block) {
            step(&mut factory, &code.insns[at], places.get(&at).copied(), &mut held, &mut uses);
        }
        for next in code.successors(block) {
            let both = entry[next].as_ref().map_or_else(|| held.clone(), |known| joined(known.clone(), &held));
            if entry[next].as_ref() != Some(&both) {
                entry[next] = Some(both);
                work.push(next);
            }
        }
    }
    let one = |(place, sizes): (i64, HashSet<MemorySize>)| {
        let mut sizes = sizes.into_iter();
        let only = sizes.next().filter(|_| sizes.next().is_none())?;
        (!uses.gone.contains(&place)).then_some((place, only))
    };
    uses.loads.into_iter().filter_map(one).collect()
}

/// Gives the arguments among the places `through` the types that the code loads there.
pub fn give_types(
    through: &BTreeMap<i64, MemorySize>,
    numbers: &mut BTreeMap<usize, &'static str>,
    parts: &mut BTreeMap<usize, BTreeSet<Part>>,
) {
    for (&place, &size) in through {
        let Some(argument) = Place::at(place).filter(|place| place.inside == 0).map(|place| place.index) else {
            continue;
        };
        // An argument that the code has replaced before is none.
        if !parts.contains_key(&argument) {
            continue;
        }
        if let Some(ty) = wide(size) {
            numbers.entry(argument).or_insert(ty);
        } else if let Some(ty) = scalar(size)
            && let Some(parts) = parts.get_mut(&argument)
        {
            parts.remove(&(0, 0, None));
            parts.insert((0, i64::try_from(size.size()).unwrap_or(0), Some(ty)));
        }
    }
}

/// What the code loads from the places on the stack whose addresses it takes; `frame` says that `rbp` is one.
pub fn through(code: Code<'_>, track: &Track, frame: bool) -> BTreeMap<i64, MemorySize> {
    let takes = |ins: &Instruction| {
        let base = ins.memory_base().full_register();
        let on_stack = base == Register::RSP || base == Register::RBP && frame;
        ins.mnemonic() == Mnemonic::Lea && ins.memory_index() == Register::None && on_stack
    };
    let places = code.insns.iter().enumerate().filter(|(_, ins)| takes(ins));
    loads(code, &places.filter_map(|(index, ins)| Some((index, track.place(index, ins)?))).collect())
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use iced_x86::{Decoder, DecoderOptions, Instruction, MemorySize};

    use super::loads;
    use crate::stack_pointer::Code;

    fn found(code: &[u8]) -> BTreeMap<i64, MemorySize> {
        let insns: Vec<Instruction> = Decoder::with_ip(64, code, 0x1000, DecoderOptions::NONE).into_iter().collect();
        let places = BTreeMap::from([(0, 8), (1, 24)]);
        loads(Code { insns: &insns, starts: &[0x1000], tables: &[] }, &places)
    }

    #[test]
    fn a_load_through_a_choice_of_two_addresses_types_both() {
        // lea rcx, [rsp+8]; lea rax, [rsp+24]; cmovne rax, rcx; fld qword ptr [rax]; ret
        let choice = [0x48, 0x8d, 0x4c, 0x24, 0x08, 0x48, 0x8d, 0x44, 0x24, 0x18, 0x48, 0x0f, 0x45, 0xc1];
        let load = [&choice[..], &[0xdd, 0x00, 0xc3]].concat();
        assert_eq!(found(&load), BTreeMap::from([(8, MemorySize::Float64), (24, MemorySize::Float64)]));
        // push rax behind it hands the address on.
        let pushed = [&choice[..], &[0xdd, 0x00, 0x50, 0xc3]].concat();
        assert_eq!(found(&pushed), BTreeMap::new());
        // fld qword ptr [rax+8] reads a record.
        let field = [&choice[..], &[0xdd, 0x40, 0x08, 0xc3]].concat();
        assert_eq!(found(&field), BTreeMap::new());
    }
}
