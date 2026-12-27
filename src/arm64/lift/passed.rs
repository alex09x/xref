/*
 * XRef — AArch64: the arguments of a call whose callee is not known (#484)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A call through a register or to another library takes the argument registers that the code has set
//! for it, and all before the last of them: one that nothing has written still holds a parameter.

use std::ops::Range;

use yaxpeax_arm::armv8::a64::Opcode;

use super::super::decode::Kind;
use super::access::gpr;
use super::{Line, Regs};
use crate::image::Image;

const ARGUMENTS: Regs = 0xff;

/// Whether nothing tells what the callee of `line`, a call or a jump out of `range`, takes.
fn is_unknown(image: &Image, line: &Line, range: &Range<u64>) -> bool {
    match line.kind {
        Kind::IndirectCall(_) => true,
        Kind::Jump(target) if range.contains(&target) => false,
        Kind::Call(target) | Kind::Jump(target) => {
            super::super::listing::stub_import(image, target).is_some()
                || image.function_at(target).is_none_or(|function| function.start != target)
        }
        _ => false,
    }
}

/// The argument registers that are set at the start of each block on every way to it and not read since:
/// such a value is on its way to a call.
fn on_the_way(lines: &[Line], blocks: &[Range<usize>], range: &Range<u64>) -> Vec<Regs> {
    let mut entry: Vec<Option<Regs>> = vec![None; blocks.len()];
    let Some(first) = entry.first_mut() else { return Vec::new() };
    *first = Some(0);
    let mut queue = vec![0];
    while let Some(block) = queue.pop() {
        let set = lines[blocks[block].clone()].iter().fold(entry[block].unwrap_or(0), |set, line| {
            if super::is_call(line) { 0 } else { (set & !line.reads) | (line.writes & ARGUMENTS) }
        });
        for next in super::successors(lines, blocks, block, range) {
            let both = entry[next].unwrap_or(set) & set;
            if entry[next] != Some(both) {
                entry[next] = Some(both);
                queue.push(next);
            }
        }
    }
    entry.into_iter().map(Option::unwrap_or_default).collect()
}

/// Notes on each such call how many argument registers it takes, and that it reads them.
pub(super) fn note(image: &Image, lines: &mut [Line], blocks: &[Range<usize>], range: &Range<u64>) {
    if !lines.iter().any(|line| is_unknown(image, line, range)) {
        return;
    }
    for (block, mut set) in blocks.iter().zip(on_the_way(lines, blocks, range)) {
        for at in block.clone() {
            let line = &lines[at];
            if is_unknown(image, line, range) {
                let count =
                    if set == 0 { usize::from(on_object(lines, block.start, at)) } else { set.ilog2() as usize + 1 };
                let line = &mut lines[at];
                line.passes = count;
                line.reads |= (1 << count) - 1;
                set = 0;
            } else if super::is_call(line) {
                set = 0;
            } else {
                set = (set & !line.reads) | (line.writes & ARGUMENTS);
            }
        }
    }
}

/// Whether the call at `at` goes through a table that `x0` points to: `ldr x8, [x0]; ldr x8, [x8];
/// blr x8` leaves the object in `x0`.
fn on_object(lines: &[Line], start: usize, at: usize) -> bool {
    let Kind::IndirectCall(register) = lines[at].kind else { return false };
    let mut wanted = gpr(u16::from(register));
    let mut loads = 0;
    for line in lines[start..at].iter().rev() {
        if super::is_call(line) {
            return false;
        }
        if line.writes & (wanted | gpr(0)) == 0 {
            continue;
        }
        let load = line.instruction.as_ref().is_some_and(|i| matches!(i.opcode, Opcode::LDR | Opcode::LDUR));
        if !load || line.writes != wanted || line.reads.count_ones() != 1 {
            return false;
        }
        (wanted, loads) = (line.reads, loads + 1);
        if wanted == gpr(0) {
            return loads >= 2;
        }
    }
    false
}
