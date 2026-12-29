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

use iced_x86::{Instruction, Mnemonic, OpKind};

use super::access_is_whole;
use crate::stack_frame::StackFrame;

/// The places where the code stores the first byte or word of a whole number and loads more of it behind that, with
/// the type of the number: `mov al, [rbp-8]; xor al, 20; mov [rbp-8], al` (#618). `blocks` and `succs` are the control
/// flow.
pub fn changed_in_front(
    insns: &[Instruction],
    (blocks, succs): (&[Range<usize>], &[Vec<usize>]),
    stack: &StackFrame,
) -> BTreeMap<i64, &'static str> {
    let access = |at: usize| {
        let ins = &insns[at];
        let place = *stack.norm_by_ip.get(&ins.ip())?;
        let stores = ins.op0_kind() == OpKind::Memory
            && !matches!(ins.mnemonic(), Mnemonic::Cmp | Mnemonic::Test | Mnemonic::Push | Mnemonic::Lea);
        Some((place, ins.memory_size(), stores))
    };
    let block_of = |at: usize| blocks.partition_point(|block| block.end <= at);
    let mut found = BTreeMap::new();
    for first in 0..insns.len() {
        let Some((place, size, true)) = access(first).filter(|(place, ..)| !found.contains_key(place)) else {
            continue;
        };
        if !matches!(size.size(), 1 | 2) {
            continue;
        }
        let own = block_of(first);
        let (mut open, mut seen) = (Vec::from([(own, first + 1)]), HashSet::new());
        while let Some((block, from)) = open.pop() {
            let mut range = from..blocks[block].end;
            // A longer load has the byte in it. A store as long as that ends the number.
            let next = range.find_map(|at| {
                access(at).filter(|&(at, other, stores)| {
                    at == place && other.size() > size.size() && (!stores || access_is_whole(other))
                })
            });
            match next {
                Some((_, other, false)) if access_is_whole(other) => {
                    let ty = match other.size() {
                        2 => "u16",
                        4 => "u32",
                        _ => "u64",
                    };
                    found.insert(place, ty);
                    break;
                }
                Some(_) => {}
                None => {
                    let next = succs[block].iter().filter(|&&next| seen.insert(next));
                    open.extend(next.map(|&next| (next, blocks[next].start)));
                }
            }
        }
    }
    found
}
