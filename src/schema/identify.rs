/*
 * XRef — serde type shapes: the index serde's field identifier gives each name
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A derived `Deserialize` reads a key with a field identifier: `visit_str` compares the key with
//! each name and gives `__Field::__fieldN`, where N is the field's index in declaration order. A
//! sequence holds the fields in that order too, so N is also the field's position. Inlined into
//! a reader, one arm of the match looks like this:
//!
//! ```text
//! mov rax, 0x4e79616c70736964    ; "displayN", the first eight bytes of the name
//! cmp [rsi], rax
//! jne next
//! mov al, 2                      ; __field2
//! jmp matched
//! ```
//!
//! Each run of code that ends in a jump or a return after setting a small number is read: the
//! bytes it compares the key with tell which name it matches, and the number is that name's
//! index. The bytes may be a number in a register (anywhere in the name) or a number compared
//! with memory at an offset (that part of the name).

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use iced_x86::{ConditionCode, FlowControl, Instruction, InstructionInfoFactory, Mnemonic, OpAccess, OpKind, Register};

use super::index::Index;
use taken::{clobbers, taken};

mod taken;

/// Functions of one type looked at.
const FUNCTIONS: usize = 16;
/// Those and the functions they call, at most.
const CALLEES: usize = 96;
/// Instructions of a run looked at, back from its end.
const RUN: usize = 48;
/// Bytes a run must compare to name a field, fewer for a shorter name.
const TELLING: usize = 4;

/// The index of each name, as far as the field identifier gives it.
pub struct Identified {
    /// For each name: its index in declaration order.
    pub at: Vec<Option<usize>>,
    /// A function the indices were read from.
    pub function: Option<u64>,
    /// Names given more than one index, or an index another name has too.
    pub unclear: Vec<String>,
}

/// The bytes one instruction compares a key with.
enum Bytes {
    /// At this offset of the key.
    At(usize, Vec<u8>),
    /// Somewhere in it: a number that goes through a register first.
    Anywhere(Vec<u8>),
}

fn printable(bytes: &[u8]) -> bool {
    !bytes.is_empty() && bytes.iter().all(|byte| (0x20..0x7f).contains(byte))
}

fn immediate(ins: &Instruction) -> Option<u64> {
    (0..ins.op_count()).find_map(|op| {
        let kind = ins.op_kind(op);
        let is_immediate = matches!(
            kind,
            OpKind::Immediate8
                | OpKind::Immediate16
                | OpKind::Immediate32
                | OpKind::Immediate64
                | OpKind::Immediate8to16
                | OpKind::Immediate8to32
                | OpKind::Immediate8to64
                | OpKind::Immediate32to64
        );
        is_immediate.then(|| ins.immediate(op))
    })
}

/// Whether `ins` leaves the zero flag telling equal operands: `test` ands them instead.
fn compares(ins: &Instruction) -> bool {
    matches!(ins.mnemonic(), Mnemonic::Cmp | Mnemonic::Xor | Mnemonic::Sub)
}

/// Whether `register` is compared by an instruction of `rest` before anything else writes it.
fn compared_later(rest: &[Instruction], register: Register) -> bool {
    let full = register.full_register();
    for ins in rest {
        let uses = (0..ins.op_count())
            .any(|op| ins.op_kind(op) == OpKind::Register && ins.op_register(op).full_register() == full);
        if uses && compares(ins) {
            return true;
        }
        if ins.op0_kind() == OpKind::Register && ins.op0_register().full_register() == full {
            return false;
        }
    }
    false
}

/// The bytes the instruction at the head of `run` compares a key with: a number compared with
/// memory, or one compared with a register, or loaded into one that is compared next.
fn compared(run: &[Instruction]) -> Option<Bytes> {
    let (ins, rest) = run.split_first()?;
    let value = immediate(ins)?;
    let memory = (0..ins.op_count()).any(|op| ins.op_kind(op) == OpKind::Memory);
    if memory {
        let base = ins.memory_base();
        let keyed = ins.memory_index() == Register::None
            && !matches!(base, Register::None | Register::RIP | Register::RSP | Register::RBP);
        let width = ins.memory_size().size().min(8);
        let bytes = value.to_le_bytes()[..width].to_vec();
        let offset = usize::try_from(ins.memory_displacement64()).ok()?;
        return (keyed && compares(ins) && printable(&bytes)).then_some(Bytes::At(offset, bytes));
    }
    let loaded = ins.mnemonic() == Mnemonic::Mov
        && ins.op0_kind() == OpKind::Register
        && compared_later(rest, ins.op0_register());
    let significant = usize::try_from(8 - value.leading_zeros() / 8).ok()?;
    let bytes = value.to_le_bytes()[..significant].to_vec();
    ((compares(ins) || loaded) && bytes.len() >= 2 && printable(&bytes)).then_some(Bytes::Anywhere(bytes))
}

/// A small number an instruction sets, with the register it goes to.
fn small_set(ins: &Instruction) -> Option<(u64, Register)> {
    let register = ins.op0_register();
    let narrow = register.is_gpr8() || register.is_gpr32();
    match ins.mnemonic() {
        Mnemonic::Mov if ins.op0_kind() == OpKind::Register && narrow => Some((immediate(ins)?, register)),
        Mnemonic::Xor
            if register.is_gpr32() && ins.op1_kind() == OpKind::Register && ins.op1_register() == register =>
        {
            Some((0, register))
        }
        _ => None,
    }
}

/// The index a run gives, with the register it is in and the place in the run it is set at: the
/// one number below `count` it sets that nothing after it overwrites. A call after it may
/// overwrite it: a `missing_field("name")` report sets the name's length first. Two such numbers
/// in two registers leave the index unknown: either may be the tag.
fn given(run: &[Instruction], count: usize, factory: &mut InstructionInfoFactory) -> Option<(usize, Register, usize)> {
    let mut kept: Vec<(usize, Register, usize)> = Vec::new();
    for (at, ins) in run.iter().enumerate() {
        let Some((value, register)) = small_set(ins) else { continue };
        let Some(value) = usize::try_from(value).ok().filter(|value| *value < count) else { continue };
        let overwritten = run[at + 1..].iter().any(|later| {
            let call = matches!(later.flow_control(), FlowControl::Call | FlowControl::IndirectCall);
            call || factory.info(later).used_registers().iter().any(|used| {
                let writes = matches!(
                    used.access(),
                    OpAccess::Write | OpAccess::CondWrite | OpAccess::ReadWrite | OpAccess::ReadCondWrite
                );
                writes && clobbers(used.register(), register)
            })
        });
        if !overwritten {
            kept.push((value, register, at));
        }
    }
    match kept.as_slice() {
        [one] => Some(*one),
        _ => None,
    }
}

/// Whether a run branches on its compares from `first`, its first compare of the key, on, and
/// calls nothing there. A field identifier compares, leaves on a key that differs, and sets a
/// number; a reader that jumps from a compare straight into the field's code reads the value
/// there with a call, and a number it sets after that is its own. A long name compared by a call
/// is not read either.
fn settled(run: &[Instruction], first: usize) -> bool {
    let flows = || run[first..].iter().map(Instruction::flow_control);
    flows().any(|flow| flow == FlowControl::ConditionalBranch)
        && !flows().any(|flow| matches!(flow, FlowControl::Call | FlowControl::IndirectCall))
}

/// The name a run matches, the one its bytes fit best and alone at the top, with the place of
/// the first instruction that compares it.
fn matched(run: &[Instruction], names: &[&[u8]]) -> Option<(usize, usize)> {
    let mut score = vec![0usize; names.len()];
    let mut ruled_out = vec![false; names.len()];
    let mut first: Vec<Option<usize>> = vec![None; names.len()];
    for at in 0..run.len() {
        match compared(&run[at..]) {
            Some(Bytes::At(offset, bytes)) => {
                for (name_at, name) in names.iter().enumerate() {
                    if name.get(offset..offset.saturating_add(bytes.len())) == Some(bytes.as_slice()) {
                        score[name_at] += bytes.len();
                        first[name_at].get_or_insert(at);
                    } else {
                        ruled_out[name_at] = true;
                    }
                }
            }
            Some(Bytes::Anywhere(bytes)) => {
                for (name_at, name) in names.iter().enumerate() {
                    if name.windows(bytes.len()).any(|window| window == bytes.as_slice()) {
                        score[name_at] += bytes.len();
                        first[name_at].get_or_insert(at);
                    }
                }
            }
            None => {}
        }
    }
    let fits = |at: usize| !ruled_out[at] && score[at] >= names[at].len().min(TELLING);
    let best = (0..names.len()).filter(|at| fits(*at)).max_by_key(|at| score[*at])?;
    let alone = (0..names.len()).filter(|at| fits(*at)).all(|at| at == best || score[at] < score[best]);
    alone.then_some(best).zip(first[best])
}

/// The functions of one type and the functions they call: a key may be read by a function of
/// the format, the field identifier inlined into it, which the type's reader calls.
fn candidates(index: &Index<'_>, functions: &[Range<u64>]) -> Vec<Range<u64>> {
    let mut starts = BTreeSet::new();
    let readers: Vec<Range<u64>> =
        functions.iter().filter(|function| starts.insert(function.start)).take(FUNCTIONS).cloned().collect();
    let mut found = readers.clone();
    for reader in &readers {
        for ins in super::strings::listing(index.image, reader) {
            let Some(target) = crate::scan::branch_target(&ins).filter(|_| ins.flow_control() == FlowControl::Call)
            else {
                continue;
            };
            let callee = index.image.function_at(target).filter(|callee| callee.start == target);
            if let Some(callee) = callee.filter(|callee| found.len() < CALLEES && starts.insert(callee.start)) {
                found.push(callee);
            }
        }
    }
    found
}

/// The `(name, index)` each run of `listing` gives. A run ends at a jump or a return, and gives
/// an index only when the code it goes to takes it.
fn read(
    listing: &[Instruction],
    names: &[&[u8]],
    count: usize,
    factory: &mut InstructionInfoFactory,
) -> Vec<(usize, usize)> {
    let mut found = Vec::new();
    let mut start = 0;
    for (at, ins) in listing.iter().enumerate() {
        let ends = matches!(
            ins.flow_control(),
            FlowControl::UnconditionalBranch | FlowControl::IndirectBranch | FlowControl::Return
        );
        if !ends {
            continue;
        }
        let run = &listing[start.max(at.saturating_sub(RUN))..at];
        start = at + 1;
        // Past a jump taken when the bytes are equal the run goes on only for a key that differs:
        // what came before, a number set included, says nothing of it.
        let equal = run.iter().rposition(|ins| {
            ins.flow_control() == FlowControl::ConditionalBranch && ins.condition_code() == ConditionCode::e
        });
        let run = &run[equal.map_or(0, |at| at + 1)..];
        if let Some((name, first)) = matched(run, names)
            && settled(run, first)
            && let Some((value, register, set)) = given(run, count, factory)
            && taken(listing, run, set, ins, register, value, factory)
        {
            found.push((name, value));
        }
    }
    found
}

/// The index of each of `names` names from the ones the runs gave (`seen`): a name given one
/// index that no other name was given keeps it, and when the others all have one, the name given
/// none takes the one left over. That needs no index read for a type of one field: its one name
/// has nowhere else to go. The names given more than one, or a shared one, are returned as
/// unclear.
fn resolve(seen: &BTreeMap<usize, BTreeSet<usize>>, names: usize, count: usize) -> (Vec<Option<usize>>, Vec<usize>) {
    let mut claims: BTreeMap<usize, usize> = BTreeMap::new();
    for value in seen.values().flatten() {
        *claims.entry(*value).or_default() += 1;
    }
    let mut at = vec![None; names];
    let mut unclear = Vec::new();
    for (name, values) in seen {
        match values.iter().collect::<Vec<_>>().as_slice() {
            [value] if claims.get(value) == Some(&1) => at[*name] = Some(**value),
            _ => unclear.push(*name),
        }
    }
    let open: Vec<usize> = (0..names).filter(|name| at[*name].is_none() && !seen.contains_key(name)).collect();
    let free: Vec<usize> = (0..count).filter(|value| !at.contains(&Some(*value))).collect();
    if let ([name], [value]) = (open.as_slice(), free.as_slice())
        && names == count
        && unclear.is_empty()
    {
        at[*name] = Some(*value);
    }
    (at, unclear)
}

/// The index of each of `names` (as many as the type has fields: `count`) that the field
/// identifier in `functions` or a function they call gives.
pub fn indices(index: &Index<'_>, functions: &[Range<u64>], names: &[String], count: usize) -> Identified {
    let bytes: Vec<&[u8]> = names.iter().map(String::as_bytes).collect();
    let mut seen: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
    let mut function_read = None;
    let mut factory = InstructionInfoFactory::new();
    for function in &candidates(index, functions) {
        let listing = super::strings::listing(index.image, function);
        for (name, value) in read(&listing, &bytes, count, &mut factory) {
            seen.entry(name).or_default().insert(value);
            function_read.get_or_insert(function.start);
        }
    }
    let (at, unclear) = resolve(&seen, names.len(), count);
    Identified { at, function: function_read, unclear: unclear.into_iter().map(|name| names[name].clone()).collect() }
}

#[cfg(test)]
#[path = "identify_tests.rs"]
mod tests;
