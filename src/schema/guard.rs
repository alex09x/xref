/*
 * XRef — serde type shapes: the branch that decides whether a serializer writes a key, and what it tests
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A key write sits under a branch for one of three reasons, and only the first leaves a field
//! out:
//!
//! ```text
//! cmp qword ptr [rax+0x128], 0 ; jne write     skip_serializing_if: a field of the value
//! call serialize_entry; test rax, rax; jne out the error exit of the write before
//! cmp byte ptr [r15+0xb], 0 ; jne write        a setting of the serializer, the same for
//!                                              every key: MessagePack as a map or an array
//! ```

use iced_x86::{FlowControl, Instruction, Mnemonic, OpKind, Register};

use super::code::{Body, Shut, writes};

/// Instructions before a branch looked at for what set the value it tests.
const GUARD_WINDOW: usize = 12;
/// Bytes of a return place a call's result is read from.
const RETURN_SLOT: u64 = 16;
/// Branches before a key write that only grow the output buffer, looked past for the one that
/// decides whether the key is written.
const DETOURS: usize = 8;
/// Moves the compiler may put between a test and the branch on it.
const MOVES_BEFORE_BRANCH: usize = 3;

/// What the branch before a key write tests.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Guard {
    /// The data being serialized: the field is left out when the test says so.
    Predicate,
    /// The result of the call before it: an error exit.
    ErrorCheck,
    Unknown,
}

/// What decides whether the key loaded at a site is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Deciding {
    /// No branch lies between the write before it and this one.
    Nothing,
    /// The branch at this index, and the index its way around the write goes to.
    Branch(usize, Option<usize>),
    Unknown,
}

fn tests_memory(instruction: &Instruction) -> bool {
    (0..instruction.op_count()).any(|operand| instruction.op_kind(operand) == OpKind::Memory)
}

/// Whether the stack slot `listing[load]` reads is the return place of the call before it: the
/// call was given the slot's address in rdi, so what is read is the call's result.
///
/// ```text
/// lea rdi, [rsp+0x20]; call serialize_struct
/// movzx eax, byte ptr [rsp+0x28]; cmp al, 0xff; je exit
/// ```
fn reads_return_slot(body: &Body, load: usize) -> bool {
    let on_stack = |i: &Instruction| i.memory_base() == Register::RSP && i.memory_index() == Register::None;
    let read = &body.listing[load];
    if !on_stack(read) {
        return false;
    }
    let mut call = None;
    for at in (0..load).rev().take(GUARD_WINDOW) {
        match body.listing[at].flow_control() {
            FlowControl::Call | FlowControl::IndirectCall => {
                call = Some(at);
                break;
            }
            FlowControl::Next => {}
            _ => return false,
        }
    }
    let given = call.and_then(|call| body.straight_before(call).find(|at| writes(&body.listing[*at], Register::RDI)));
    given.map(|at| &body.listing[at]).is_some_and(|place| {
        let offset = read.memory_displacement64().wrapping_sub(place.memory_displacement64());
        place.mnemonic() == Mnemonic::Lea && on_stack(place) && offset < RETURN_SLOT
    })
}

/// Index of the `cmp` or `test` whose flags the branch at `listing[branch]` reads. Moves between
/// the two leave the flags alone:
///
/// ```text
/// cmp byte ptr [rsp+0x1b], 0; mov [rsp+0x28], r14; jne write
/// ```
fn setter_of(body: &Body, branch: usize) -> Option<usize> {
    let moves = |at: &usize| {
        matches!(
            body.listing[*at].mnemonic(),
            Mnemonic::Mov | Mnemonic::Movzx | Mnemonic::Movsx | Mnemonic::Movsxd | Mnemonic::Lea
        ) || matches!(
            body.listing[*at].mnemonic(),
            Mnemonic::Movups | Mnemonic::Movaps | Mnemonic::Movdqa | Mnemonic::Movdqu
        )
    };
    let set = (0..branch).rev().take(MOVES_BEFORE_BRANCH + 1).find(|at| !moves(at))?;
    matches!(body.listing[set].mnemonic(), Mnemonic::Cmp | Mnemonic::Test).then_some(set)
}

/// Whether `setter` tests a `bool` in al: `test al, al`, `test al, 1`, `cmp al, 0`. After a call
/// that is the answer of a predicate as often as a result with nothing in it.
fn tests_bool(setter: &Instruction) -> bool {
    setter.op0_kind() == OpKind::Register
        && setter.op0_register() == Register::AL
        && (setter.op1_kind() == OpKind::Register || setter.try_immediate(1).is_ok_and(|value| value <= 1))
}

/// Classify the conditional branch at `listing[branch]` by the flags it reads.
///
/// The test is followed back to where its value came from. A register a call must preserve, and
/// memory read through one or through a pointer loaded after the call, hold the data being
/// serialized. Only rax and the call's return place hold the call's result:
///
/// ```text
/// call reserve                        ; checks nothing
/// mov rax, [rsp+0x30]                 ; self
/// cmp qword ptr [rax+0x128], 0        ; a field of it
/// jne write
/// ```
pub fn guard(body: &Body, branch: usize) -> Guard {
    let Some(set) = setter_of(body, branch) else { return Guard::Unknown };
    let setter = &body.listing[set];
    let memory = tests_memory(setter);
    if memory && reads_return_slot(body, set) {
        return Guard::ErrorCheck;
    }
    // What the value is read from: the register tested, or the one the memory is read through.
    let source = match (memory, setter.op0_kind()) {
        (true, _) => setter.memory_base().full_register(),
        (false, OpKind::Register) => setter.op0_register().full_register(),
        (false, _) => return Guard::Unknown,
    };
    let kept =
        matches!(source, Register::RBX | Register::RBP | Register::R12 | Register::R13 | Register::R14 | Register::R15);
    for at in (0..set).rev().take(GUARD_WINDOW) {
        let instruction = &body.listing[at];
        match instruction.flow_control() {
            FlowControl::Call | FlowControl::IndirectCall => {
                let result = !memory && source == Register::RAX && !tests_bool(setter);
                return match (kept, result) {
                    (true, _) => Guard::Predicate,
                    (false, true) => Guard::ErrorCheck,
                    (false, false) => Guard::Unknown,
                };
            }
            FlowControl::Next => {}
            _ => break,
        }
        if writes(instruction, source) {
            let loads = matches!(instruction.mnemonic(), Mnemonic::Mov | Mnemonic::Movzx | Mnemonic::Movsx)
                && instruction.op1_kind() == OpKind::Memory;
            return match (loads, reads_return_slot(body, at), memory) {
                (false, ..) | (true, true, true) => Guard::Unknown,
                (true, true, false) => Guard::ErrorCheck,
                (true, false, _) => Guard::Predicate,
            };
        }
    }
    if kept || memory { Guard::Predicate } else { Guard::Unknown }
}

/// The branch that decides whether the key loaded at `listing[site]` is written, `previous`
/// being the load of the key before it.
pub fn deciding(body: &Body, previous: Option<usize>, site: usize) -> Deciding {
    deciding_past(body, previous, site, site, &[])
}

/// The same, looked for above `listing[below]` and with the ways `shut` taken for no way out:
/// the error exits already found between there and the write.
pub fn deciding_past(body: &Body, previous: Option<usize>, site: usize, below: usize, shut: &[Shut]) -> Deciding {
    let flow = |at: usize| body.listing[at].flow_control();
    // The block looked at: its first instruction and the one control leaves it by.
    let (mut start, mut last) = (body.block_start(below), below);
    for _ in 0..DETOURS {
        if previous.is_some_and(|before| (start..=last).contains(&before)) {
            return Deciding::Nothing;
        }
        // Above the key before without having met it: the blocks do not lie in the order they
        // run in, and a branch found from here on may be one that decides that key.
        if previous.is_some_and(|before| before >= start) {
            return Deciding::Unknown;
        }
        let entries = body.predecessors(start);
        let tests: Vec<usize> =
            entries.iter().copied().filter(|at| flow(*at) == FlowControl::ConditionalBranch).collect();
        let branch = match (tests.as_slice(), entries.as_slice()) {
            ([branch], _) => *branch,
            // One way in and no test on it: the block above goes on here. A jump through a
            // table is a test of its own.
            ([], [entry]) if flow(*entry) != FlowControl::IndirectBranch => {
                (start, last) = (body.block_start(*entry), *entry);
                continue;
            }
            _ => return Deciding::Unknown,
        };
        let falls_in = branch + 1 == start;
        let other_way = if falls_in {
            body.branch_index(branch)
        } else {
            Some(branch + 1).filter(|next| *next < body.listing.len())
        };
        // The other way is a jump out of the function: an exit, with nothing to follow.
        if other_way.is_none() && body.leaves(branch) {
            return if entries.len() == 1 { Deciding::Branch(branch, None) } else { Deciding::Unknown };
        }
        let beyond = other_way.map(|at| body.flood_at_past(at, &[site], shut));
        // A way in that the branch does not send there: the branch does not decide alone.
        let sent = |entry: &usize| *entry == branch || beyond.as_ref().is_some_and(|beyond| beyond[*entry]);
        if !entries.iter().all(sent) {
            return Deciding::Unknown;
        }
        // A way around that only comes back to the write is no way out: the output buffer is
        // grown there. The branch above it decides.
        if beyond.is_some_and(|beyond| body.way_out(&beyond, shut)) {
            return Deciding::Branch(branch, other_way);
        }
        (start, last) = (body.block_start(branch), branch);
    }
    Deciding::Unknown
}

/// What a test reads, without where it stands: two tests of one place are equal.
type Tested = (Mnemonic, [OpKind; 2], [Register; 4], u64, Option<u64>);

fn tested(body: &Body, branch: usize) -> Option<Tested> {
    let setter = &body.listing[setter_of(body, branch)?];
    let registers = [setter.op0_register(), setter.op1_register(), setter.memory_base(), setter.memory_index()];
    let kinds = [setter.op0_kind(), setter.op1_kind()];
    Some((setter.mnemonic(), kinds, registers, setter.memory_displacement64(), setter.try_immediate(1).ok()))
}

/// The branches deciding the key writes at `sites` when every one of them tests the same place
/// in memory. No field is tested then: the serializer writes its keys or not at all, as
/// `rmp-serde` does for a struct kept as a map or as an array.
pub fn one_setting(body: &Body, sites: &[usize]) -> Option<Vec<usize>> {
    if sites.len() < 2 {
        return None;
    }
    let branch =
        |(at, site): (usize, &usize)| match deciding(body, at.checked_sub(1).map(|before| sites[before]), *site) {
            Deciding::Branch(branch, _) => Some(branch),
            Deciding::Nothing | Deciding::Unknown => None,
        };
    let branches: Vec<usize> = sites.iter().enumerate().map(branch).collect::<Option<_>>()?;
    let tests: Vec<Tested> = branches.iter().map(|branch| tested(body, *branch)).collect::<Option<_>>()?;
    // The error exit of the write before each key tests one place too: the call's result.
    let of_data = tests[0].1.contains(&OpKind::Memory) && guard(body, branches[0]) == Guard::Predicate;
    (of_data && tests.windows(2).all(|pair| pair[0] == pair[1])).then_some(branches)
}
