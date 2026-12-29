/*
 * XRef — how many bits of its result a function sets
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! `call f; mov eax, eax` takes the low half of what `f` returns. When `f` sets no more than that, the listing
//! needs no cast. The instructions of `f` tell: how much of `rax` is set where it returns.

use std::collections::{BTreeSet, HashMap};

use iced_x86::{FlowControl, Instruction, InstructionInfoFactory, OpAccess, Register};

use crate::image::Image;
use crate::scan::{branch_target, decode};
use crate::ssa_webs::SsaCfg;
use crate::tables::Table;

/// How many callees deep the result of a call that a function returns is looked for.
const DEPTH: usize = 3;

/// The functions that are known, by their address; none for one that is being read.
#[derive(Default)]
struct Results(HashMap<u64, Option<u8>>);

impl Results {
    /// How many low bits of `rax` the function at `start` can set; none when it is not in this file.
    fn of(&mut self, image: &Image, start: u64, depth: usize) -> Option<u8> {
        if let Some(&known) = self.0.get(&start) {
            return known;
        }
        let code = image.function_at(start).filter(|code| code.start == start)?;
        self.0.insert(start, Some(64));
        let mut lines = Vec::new();
        decode(image.code(&code)?, code.start, |ins| lines.push(*ins));
        // The arms of a `switch` go on inside of the function.
        let jumps = lines.iter().any(|ins| ins.flow_control() == FlowControl::IndirectBranch);
        let tables = if jumps { crate::tables::tables_with_exits(image, &code) } else { Vec::new() };
        let bits = self.at_return(image, (&lines, &tables), depth);
        self.0.insert(start, Some(bits));
        Some(bits)
    }

    fn called(&mut self, image: &Image, target: Option<u64>, depth: usize) -> u8 {
        let target = target.filter(|_| depth < DEPTH);
        target.and_then(|target| self.of(image, target, depth + 1)).unwrap_or(64)
    }

    fn at_return(&mut self, image: &Image, (lines, tables): (&[Instruction], &[Table]), depth: usize) -> u8 {
        let index: HashMap<u64, usize> = lines.iter().enumerate().map(|(at, ins)| (ins.ip(), at)).collect();
        let mut factory = InstructionInfoFactory::new();
        let mut before: Vec<Option<u8>> = vec![None; lines.len()];
        let Some(first) = before.first_mut() else { return 64 };
        *first = Some(0);
        let (mut queue, mut result) = (BTreeSet::from([0]), 0);
        while let Some(at) = queue.pop_first() {
            let (ins, held) = (&lines[at], before[at].unwrap_or(64));
            let target = branch_target(ins);
            let (mut next, mut after) = (vec![at + 1], held);
            match ins.flow_control() {
                FlowControl::Return => {
                    result = result.max(held);
                    continue;
                }
                FlowControl::Call | FlowControl::IndirectCall => after = self.called(image, target, depth),
                FlowControl::UnconditionalBranch | FlowControl::ConditionalBranch => {
                    let inside = target.and_then(|target| index.get(&target).copied());
                    if inside.is_none() {
                        result = result.max(self.called(image, target, depth));
                    }
                    if ins.flow_control() == FlowControl::UnconditionalBranch {
                        next.clear();
                    }
                    next.extend(inside);
                }
                FlowControl::IndirectBranch => {
                    // Another arm could set more.
                    let table = tables.iter().find(|table| table.jumps_at(ins.ip()) && table.bounded);
                    let arms = table.and_then(|table| {
                        let arms = table.arms.iter().filter(|&&arm| arm != crate::tables::NOWHERE);
                        arms.map(|arm| index.get(arm).copied()).collect::<Option<Vec<usize>>>()
                    });
                    let Some(arms) = arms.filter(|arms| !arms.is_empty()) else { return 64 };
                    next = arms;
                }
                FlowControl::Exception | FlowControl::Interrupt => continue,
                _ => after = written(&mut factory, ins, held),
            }
            for next in next.into_iter().filter(|&next| next < lines.len()) {
                if before[next].is_none_or(|known| known < after) {
                    before[next] = Some(after);
                    queue.insert(next);
                }
            }
        }
        result
    }
}

/// How many low bits `rax` can have set after `ins`, which had `held` before it.
fn written(factory: &mut InstructionInfoFactory, ins: &Instruction, held: u8) -> u8 {
    let sets = |access: OpAccess| {
        matches!(access, OpAccess::Write | OpAccess::ReadWrite | OpAccess::CondWrite | OpAccess::ReadCondWrite)
    };
    let used = factory.info(ins).used_registers().iter();
    let set = used.filter(|used| used.register().full_register() == Register::RAX && sets(used.access()));
    let parts = set.map(|used| (used.register().size(), used.access())).max_by_key(|&(size, _)| size);
    let Some((size, access)) = parts else { return held };
    let bits = crate::widths::written(ins, Register::RAX, &|| None);
    // The rest of the register stays as it was.
    let keeps = size < 4 || matches!(access, OpAccess::CondWrite | OpAccess::ReadCondWrite);
    if keeps { bits.max(held) } else { bits }
}

/// How many low bits of `rax` the function at `start` can set; none when it is not in this file.
pub fn of(image: &Image, start: u64) -> Option<u8> {
    let known = image.metadata.result_bits.lock().ok().and_then(|known| known.get(&start).copied());
    known.unwrap_or_else(|| {
        let bits = Results::default().of(image, start, 0);
        if let Ok(mut known) = image.metadata.result_bits.lock() {
            known.insert(start, bits);
        }
        bits
    })
}

/// The functions that `ssa` calls, each with how many bits of its result it sets.
pub fn of_callees(image: &Image, ssa: &SsaCfg) -> Vec<(u64, u8)> {
    let calls = ssa.insns.iter().filter(|ins| ins.flow_control() == FlowControl::Call);
    let targets: BTreeSet<u64> = calls.filter_map(branch_target).collect();
    targets.into_iter().filter_map(|target| Some((target, of(image, target)?))).collect()
}

#[cfg(test)]
mod tests {
    use super::Results;
    use crate::image::{Image, Segment};

    #[test]
    fn a_function_sets_as_much_of_its_result_as_its_last_instructions_say() {
        for (code, bits) in [
            // xor eax, eax; test edi, edi; sete al; ret
            (&[0x31, 0xc0, 0x85, 0xff, 0x0f, 0x94, 0xc0, 0xc3][..], 8),
            // mov rax, [rdi]; mov eax, [rax]; ret
            (&[0x48, 0x8b, 0x07, 0x8b, 0x00, 0xc3], 32),
            // movzx eax, dil; test edi, edi; je +3; mov rax, rdi; ret
            (&[0x40, 0x0f, 0xb6, 0xc7, 0x85, 0xff, 0x74, 0x03, 0x48, 0x89, 0xf8, 0xc3], 64),
            // mov rax, rdi; mov al, 1; ret
            (&[0x48, 0x89, 0xf8, 0xb0, 0x01, 0xc3], 64),
            // mov eax, 5; jmp rdx
            (&[0xb8, 5, 0, 0, 0, 0xff, 0xe2], 64),
        ] {
            let image = Image {
                data: code.to_vec(),
                segments: vec![Segment { va: 0x1000, offset: 0, size: code.len() }],
                functions: std::iter::once(0x1000..0x1000 + code.len() as u64).collect(),
                pointers: Vec::new(),
                imports: Vec::new(),
                symbols: Vec::new(),
                metadata: crate::image_format::Metadata::default(),
            };
            assert_eq!(Results::default().of(&image, 0x1000, 0), Some(bits), "{code:x?}");
        }
    }
}
