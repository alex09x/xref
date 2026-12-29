/*
 * XRef — stores to the first byte or word of a whole number on the stack
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Code without optimization computes in the size that is enough for the result: `x ^= 20` of an `int` changes one byte
//! of its place on the stack. The other bytes stay, and a later load of the whole number has them.

use std::collections::{BTreeMap, HashSet};
use std::ops::Range;

use iced_x86::{Instruction, MemorySize, Mnemonic, OpKind};

use super::access_is_whole;
use crate::stack_frame::StackFrame;

/// The places where the code stores the first byte or word of a whole number and loads more of it behind that, with
/// the type of the number: `mov al, [rbp-8]; xor al, 20; mov [rbp-8], al` (#618). A longer value stands there in front of
/// the store. `blocks` and `succs` are the control flow.
pub fn changed_in_front(
    insns: &[Instruction],
    (blocks, succs): (&[Range<usize>], &[Vec<usize>]),
    stack: &StackFrame,
) -> BTreeMap<i64, &'static str> {
    let access = |at: usize| {
        let ins = &insns[at];
        let place = *stack.norm_by_ip.get(&ins.ip()).filter(|_| ins.mnemonic() != Mnemonic::Lea)?;
        // `add dword ptr [rbp-8], 1` reads what stands there.
        let stores = ins.op0_kind() == OpKind::Memory && ins.mnemonic() == Mnemonic::Mov;
        Some((place, ins.memory_size(), stores))
    };
    let bytes = |size: MemorySize| i64::try_from(size.size()).unwrap_or(0);
    let block_of = |at: usize| blocks.partition_point(|block| block.end <= at);
    let mut preds = vec![Vec::new(); blocks.len()];
    for (block, succs) in succs.iter().enumerate() {
        for &next in succs {
            preds[next].push(block);
        }
    }
    // Whether a store of more bytes than `size` at `place` is on each way to the instruction `first`. Another variable
    // that had the place before is on some of them.
    let is_longer_before = |place: i64, size: MemorySize, first: usize| {
        let own = block_of(first);
        let (mut open, mut seen) = (Vec::from([(own, first)]), HashSet::new());
        while let Some((block, to)) = open.pop() {
            let mut stores = (blocks[block].start..to).filter_map(access).filter(|&(.., stores)| stores);
            if stores.any(|(at, other, _)| at <= place && at + bytes(other) > place + bytes(size)) {
                continue;
            }
            // The caller has stored a parameter.
            if block == 0 && place + stack.frame_sp < 0 {
                return false;
            }
            let before = preds[block].iter().filter(|&&before| seen.insert(before));
            open.extend(before.map(|&before| (before, blocks[before].end)));
        }
        true
    };
    let mut found = BTreeMap::new();
    for first in 0..insns.len() {
        let Some((place, size, true)) = access(first).filter(|(place, ..)| !found.contains_key(place)) else {
            continue;
        };
        if !matches!(size.size(), 1 | 2) {
            continue;
        }
        let (mut open, mut seen) = (Vec::from([(block_of(first), first + 1)]), HashSet::new());
        let mut most = 0;
        while let Some((block, from)) = open.pop() {
            let mut kept = true;
            for (at, other, stores) in (from..blocks[block].end).filter_map(access) {
                if stores && at <= place && at + bytes(other) >= place + bytes(size) {
                    // Nothing of the byte is left.
                    kept = false;
                    break;
                }
                if !stores && at == place && other.size() > size.size() && access_is_whole(other) {
                    most = most.max(other.size());
                }
            }
            if kept {
                let next = succs[block].iter().filter(|&&next| seen.insert(next));
                open.extend(next.map(|&next| (next, blocks[next].start)));
            }
        }
        let ty = match most {
            2 => "u16",
            4 => "u32",
            8 => "u64",
            _ => continue,
        };
        if is_longer_before(place, size, first) {
            found.insert(place, ty);
        }
    }
    found
}
