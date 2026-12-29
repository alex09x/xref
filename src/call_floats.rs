/*
 * XRef — the floating-point arguments and results of calls (#486, #489)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! What a call passes and returns in xmm registers. The code of the callee says it when there is some.
//! For a call through a pointer or to another library the calling code does: a register that it has set
//! and not read is an argument, and when it reads `xmm0` after the call the callee has returned a
//! number in it.

use std::collections::HashMap;
use std::ops::Range;

use iced_x86::{FlowControl, Instruction, InstructionInfoFactory, Mnemonic, OpKind, Register};

use crate::call_regs::Imports;
use crate::image::Image;
use crate::runtime::RuntimeMap;
use crate::sig::xmm::{F32, F64, FloatParam, xmm_index, xmm_rw};

/// The floating-point side of one call.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CallFloats {
    /// `xmm0` to `xmm7` that hold arguments.
    pub args: u8,
    /// The type of the result in `xmm0`.
    pub result: Option<&'static str>,
}

/// The code of a function as blocks.
#[derive(Clone, Copy)]
pub struct Blocks<'a> {
    pub insns: &'a [Instruction],
    pub ranges: &'a [Range<usize>],
    pub succs: &'a [Vec<usize>],
}

fn calls(ins: &Instruction) -> bool {
    matches!(ins.flow_control(), FlowControl::Call | FlowControl::IndirectCall)
}

impl Blocks<'_> {
    /// Walks the ways on from the instruction behind `at` in `block`. `step` tells what one instruction
    /// says, `None` when it says nothing yet; a way ends at a call and at the end of the function.
    pub fn after<T>(self, block: usize, at: usize, mut step: impl FnMut(usize) -> Option<Option<T>>) -> Option<T> {
        let mut seen = vec![false; self.ranges.len()];
        let mut queue = vec![(block, at + 1)];
        while let Some((block, from)) = queue.pop() {
            let mut ended = false;
            for (index, ins) in self.insns.iter().enumerate().take(self.ranges[block].end).skip(from) {
                if let Some(answer) = step(index) {
                    if answer.is_some() {
                        return answer;
                    }
                    ended = true;
                    break;
                }
                if calls(ins) {
                    ended = true;
                    break;
                }
            }
            if !ended {
                for &next in &self.succs[block] {
                    if !std::mem::replace(&mut seen[next], true) {
                        queue.push((next, self.ranges[next].start));
                    }
                }
            }
        }
        None
    }

    /// Whether the code behind the call `at` reads `rax` before it writes it.
    pub fn reads_rax(self, block: usize, at: usize) -> bool {
        let mut factory = InstructionInfoFactory::new();
        let step = |index: usize| {
            let ins = &self.insns[index];
            if crate::sig::zero_idiom_reg(ins) == Some(Register::RAX) {
                return Some(None);
            }
            let info = factory.info(ins);
            let mut used = info.used_registers().iter().filter(|used| used.register().full_register() == Register::RAX);
            let first = used.next()?;
            let reads = |access| !matches!(access, iced_x86::OpAccess::Write | iced_x86::OpAccess::CondWrite);
            Some((reads(first.access()) || used.any(|used| reads(used.access()))).then_some(()))
        };
        self.after(block, at, step).is_some()
    }
}

/// What a function leaves for its caller in the registers of floating-point results.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Left {
    #[default]
    Nothing,
    /// The result of a call that returns a number of this type.
    Number(&'static str),
    /// A value that the function has not read: a result that is not told apart, such as a vector.
    Something,
}

/// What stands in `xmm0`, or on the x87 stack, when the function returns, as far as nothing has read it.
pub fn left(blocks: Blocks<'_>, calls_of: &HashMap<u64, CallFloats>, fpu: Option<&crate::fpu::Stack>) -> Left {
    const NOTHING: u8 = 1;
    const VALUE: u8 = 2;
    const DOUBLE: u8 = 4;
    const FLOAT: u8 = 8;
    if fpu.is_some_and(|stack| stack.returns || !stack.known) {
        return Left::Something;
    }
    let mut factory = InstructionInfoFactory::new();
    let (mut entry, mut queue, mut at_end) = (vec![0u8; blocks.ranges.len()], vec![0], 0);
    entry[0] = NOTHING;
    while let Some(block) = queue.pop() {
        let mut state = entry[block];
        for ins in &blocks.insns[blocks.ranges[block].clone()] {
            if ins.flow_control() == FlowControl::Return {
                at_end |= state;
            } else if calls(ins) {
                state = match calls_of.get(&ins.ip()).and_then(|call| call.result) {
                    Some(F32) => FLOAT,
                    Some(_) => DOUBLE,
                    None => NOTHING,
                };
            } else {
                let (read, written) = xmm_rw(&mut factory, ins);
                state = if written & 1 != 0 {
                    VALUE
                } else if read & 1 != 0 {
                    NOTHING
                } else {
                    state
                };
            }
        }
        for &next in &blocks.succs[block] {
            if entry[next] | state != entry[next] {
                entry[next] |= state;
                queue.push(next);
            }
        }
    }
    match at_end {
        0 | NOTHING => Left::Nothing,
        DOUBLE => Left::Number(F64),
        FLOAT => Left::Number(F32),
        _ => Left::Something,
    }
}

/// The type of the number that `ins` reads from `xmm0`: none for a vector.
fn number(ins: &Instruction) -> Option<&'static str> {
    use Mnemonic as M;
    let vector = |operand: u32| ins.op_kind(operand) == OpKind::Memory && ins.memory_size().size() > 8;
    match ins.mnemonic() {
        M::Movdqa | M::Movdqu | M::Vmovdqa | M::Vmovdqu => None,
        M::Movaps | M::Movapd | M::Movups | M::Movupd | M::Vmovaps | M::Vmovapd | M::Vmovups | M::Vmovupd => {
            (!vector(0)).then_some(F64)
        }
        M::Movq | M::Vmovq | M::Movlps | M::Movlpd => Some(F64),
        M::Movd | M::Vmovd => Some(F32),
        mnemonic => crate::sig::xmm::read_width(mnemonic),
    }
}

/// The type of the number that the code behind the call `at` finds in `xmm0`, when it reads the register
/// before it writes it.
fn found_after(image: &Image, blocks: Blocks<'_>, block: usize, at: usize) -> Option<&'static str> {
    let mut factory = InstructionInfoFactory::new();
    blocks.after(block, at, |index| {
        let ins = &blocks.insns[index];
        if calls(ins) {
            // The next callee can take the number.
            let target = crate::graph::call_target(image, ins)?;
            let params = crate::sig::callee_float_abi(image, target).0;
            return Some(params.iter().find(|param| param.index == 0).map(|param| param.ty));
        }
        let (read, written) = xmm_rw(&mut factory, ins);
        if read & 1 != 0 { Some(number(ins)) } else { (written & 1 != 0).then_some(None) }
    })
}

/// The xmm registers that hold values for each call in `unknown`, which nothing else tells.
fn arguments(blocks: Blocks<'_>, params: &[FloatParam], unknown: &[usize]) -> HashMap<usize, u8> {
    let mut found = HashMap::new();
    if unknown.is_empty() {
        return found;
    }
    let mut factory = InstructionInfoFactory::new();
    let own = params.iter().fold(0u8, |mask, param| mask | 1 << param.index);
    // The registers that are set and not read since, and the parameters that nothing has changed.
    let mut entry: Vec<Option<(u8, u8)>> = vec![None; blocks.ranges.len()];
    let mut queue = vec![0];
    entry[0] = Some((0, own));
    while let Some(block) = queue.pop() {
        let Some((mut set, mut intact)) = entry[block] else { continue };
        for index in blocks.ranges[block].clone() {
            let ins = &blocks.insns[index];
            if unknown.binary_search(&index).is_ok() {
                found.insert(index, held(set, intact));
            }
            if calls(ins) {
                (set, intact) = (0, 0);
                continue;
            }
            let (read, written) = xmm_rw(&mut factory, ins);
            let low = |mask: u16| u8::try_from(mask & 0xff).unwrap_or(0);
            let named = (ins.op0_kind() == OpKind::Register).then(|| xmm_index(ins.op0_register())).flatten();
            let named = named.filter(|&index| index < 8).map_or(0, |index| 1u8 << index);
            set = (set & !low(read) & !low(written)) | (named & low(written));
            intact &= !low(written);
        }
        for &next in &blocks.succs[block] {
            let both = entry[next].map_or((set, intact), |(a, b)| (a & set, b & intact));
            if entry[next] != Some(both) {
                entry[next] = Some(both);
                queue.push(next);
            }
        }
    }
    found
}

/// The argument registers among those that are `set`. System V counts them from `xmm0`, and one that the
/// code skips still holds a parameter. Windows x64 gives each argument the register of its place.
fn held(set: u8, intact: u8) -> u8 {
    if crate::abi::current() == crate::abi::Abi::Win64 {
        return set & 0xf;
    }
    if set == 0 {
        return 0;
    }
    let last = set.ilog2();
    let filled = |index: &u32| (set | intact) & (1 << index) != 0;
    let run = (0..=last).take_while(filled).fold(0, |mask, index| mask | 1 << index);
    // Nothing of what is set counts when the row ends before it.
    if run & set == 0 { 0 } else { run }
}

/// The floating-point arguments and results of the calls of a function, by the address of the call.
/// `ends` are the jumps that leave it for another function.
pub fn read(
    (image, runtime): (&Image, &RuntimeMap),
    blocks: Blocks<'_>,
    params: &[FloatParam],
    ends: &dyn Fn(&Instruction) -> bool,
) -> HashMap<u64, CallFloats> {
    let imports = Imports::new(image, blocks.insns);
    let mut found = HashMap::new();
    let mut unknown = Vec::new();
    for (block, range) in blocks.ranges.iter().enumerate() {
        for at in range.clone() {
            let ins = &blocks.insns[at];
            if !calls(ins) && !ends(ins) {
                continue;
            }
            let target = crate::graph::call_target(image, ins);
            let mut floats = target.map_or_else(CallFloats::default, |target| of_callee(image, runtime, target));
            if calls(ins) && floats.result.is_none() && crate::xmm_live::call_clobbers(image, target) & 1 != 0 {
                floats.result = found_after(image, blocks, block, at);
            }
            if imports.is_unknown(ins) {
                unknown.push(at);
            }
            if floats != CallFloats::default() {
                found.insert(ins.ip(), floats);
            }
        }
    }
    for (at, args) in arguments(blocks, params, &unknown) {
        if args != 0 {
            found.entry(blocks.insns[at].ip()).or_default().args |= args;
        }
    }
    found
}

/// What the code of the function at `target`, or its name, says.
fn of_callee(image: &Image, runtime: &RuntimeMap, target: u64) -> CallFloats {
    let (params, mut result) = crate::sig::callee_float_abi(image, target);
    if result.is_none()
        && let Some(code) = image.function_at(target).filter(|code| code.start == target)
        && let Some(left) = crate::sig::fn_sig(image, &code).float_ret
        && runtime.caller_stats(image, target).reads_xmm0_only()
    {
        // The function has something in `rax` too, and no caller looks at it (#486).
        result = Some(left.ty);
    }
    CallFloats {
        args: params.iter().fold(0, |mask, param| mask | 1 << param.index),
        // The callee's own signature drops a float that no caller reads; the call agrees.
        result: result.filter(|_| runtime.xmm0_result_used(image, target)),
    }
}

#[cfg(test)]
mod tests {
    use super::held;

    #[test]
    fn arguments_in_xmm_registers_start_at_the_first_one() {
        assert_eq!(held(0b11, 0), 0b11);
        // xmm1 is set, xmm0 still holds a parameter
        assert_eq!(held(0b10, 0b01), 0b11);
        // only xmm2 is set: a value on its way to somewhere else
        assert_eq!(held(0b100, 0), 0);
        assert_eq!(held(0, 0b1), 0);
    }
}
