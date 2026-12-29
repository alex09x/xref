/*
 * XRef — functions that return one byte (#488)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! `call hit; setl al; and al, bl; ret` returns a `bool`: the rest of `rax` is what the call left there,
//! and the calling convention gives it no meaning. `xor eax, eax; setl al; ret` returns an `int`.

use iced_x86::{FlowControl, Instruction, InstructionInfoFactory, Mnemonic, OpAccess, OpKind, Register};

use crate::call_floats::Blocks;
use crate::image::Image;

/// `rax` holds nothing of the function's own: the value at the entry or the result of a call.
const FOREIGN: u8 = 1;
/// A byte in `al` over such a value.
const BYTE: u8 = 2;
/// A value of the function.
const OWN: u8 = 4;
/// A number that the function has computed, with more than a byte.
const LONG: u8 = 16;
/// The result of a call that has more than a byte: `xor al, 0xff` changes a part of it and returns all.
const WIDE: u8 = 8;

/// Whether the function that `call` calls returns more than a byte.
fn is_wide(image: &Image, call: &Instruction) -> bool {
    let target = crate::graph::call_target(image, call);
    target.and_then(|target| crate::result_bits::of(image, target)).is_some_and(|bits| bits > 8)
}

/// Whether some return path leaves a byte of the function in `al` over a value that is not its own. The
/// caller cannot use more than the byte then, whatever the other paths put into the rest. Where one of them computes a
/// longer number, the path with the byte is one that never runs.
/// `no_rax` marks the calls that return nothing in `rax`.
pub fn is_left_in_al(image: &Image, blocks: Blocks<'_>, no_rax: &[bool]) -> bool {
    let returns = |index: usize| blocks.insns[index].flow_control() == FlowControl::Return;
    if !blocks.ranges.iter().flat_map(Clone::clone).any(returns) {
        return false;
    }
    let mut factory = InstructionInfoFactory::new();
    let mut entry = vec![0u8; blocks.ranges.len()];
    let mut queue = vec![0];
    entry[0] = FOREIGN;
    let mut returned = 0;
    while let Some(block) = queue.pop() {
        let mut state = entry[block];
        for index in blocks.ranges[block].clone() {
            let ins = &blocks.insns[index];
            match ins.flow_control() {
                FlowControl::Return => returned |= state,
                FlowControl::Call | FlowControl::IndirectCall if !no_rax[index] => {
                    state = if is_wide(image, ins) { WIDE } else { FOREIGN };
                }
                _ => {}
            }
            if crate::sig::zero_idiom_reg(ins) == Some(Register::RAX) {
                state = OWN;
                continue;
            }
            for used in factory.info(ins).used_registers() {
                let register = used.register();
                let writes = !matches!(used.access(), OpAccess::Read | OpAccess::CondRead);
                if register.full_register() != Register::RAX || !writes {
                    continue;
                }
                if register.size() >= 4 || register == Register::AH {
                    let moves = matches!(ins.mnemonic(), Mnemonic::Mov | Mnemonic::Movzx | Mnemonic::Movsx);
                    let long = !moves && crate::widths::written(ins, Register::RAX, &|| None) > 8;
                    state = if long && ins.op0_kind() == OpKind::Register { OWN | LONG } else { OWN };
                } else if register == Register::AX {
                    // A result of 16 bits, or a value on the way to a `setcc`.
                    let short = if state & (FOREIGN | BYTE) != 0 { FOREIGN } else { 0 };
                    state = state & (OWN | WIDE) | short;
                } else {
                    // `and al, 1` makes a `bool` of any number.
                    let changes = matches!(used.access(), OpAccess::ReadWrite) && ins.mnemonic() != Mnemonic::And;
                    if !changes {
                        // What stands above the new byte is left over.
                        state &= !LONG;
                    }
                    if state & (FOREIGN | WIDE) == 0 {
                        continue;
                    }
                    let foreign = if state & FOREIGN != 0 { BYTE } else { 0 };
                    let wide = if state & WIDE == 0 {
                        0
                    } else if changes {
                        OWN
                    } else {
                        BYTE
                    };
                    state = state & !(FOREIGN | WIDE) | foreign | wide;
                }
            }
        }
        for &next in &blocks.succs[block] {
            if entry[next] | state != entry[next] {
                entry[next] |= state;
                queue.push(next);
            }
        }
    }
    returned & BYTE != 0 && returned & LONG == 0
}
