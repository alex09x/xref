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

use iced_x86::{FlowControl, InstructionInfoFactory, OpAccess, Register};

use crate::call_floats::Blocks;

/// `rax` holds nothing of the function's own: the value at the entry or the result of a call.
const FOREIGN: u8 = 1;
/// A byte in `al` over such a value.
const BYTE: u8 = 2;
/// A value of the function.
const OWN: u8 = 4;

/// Whether some return path leaves a byte of the function in `al` over a value that is not its own. The
/// caller cannot use more than the byte then, whatever the other paths put into the rest.
/// `no_rax` marks the calls that return nothing in `rax`.
pub fn is_left_in_al(blocks: Blocks<'_>, no_rax: &[bool]) -> bool {
    let returns = |index: usize| blocks.insns[index].flow_control() == FlowControl::Return;
    if !blocks.ranges.iter().flat_map(Clone::clone).any(returns) {
        return false;
    }
    let mut factory = InstructionInfoFactory::new();
    let mut entry = vec![0u8; blocks.ranges.len()];
    let mut queue = vec![0];
    entry[0] = FOREIGN;
    let mut byte = false;
    while let Some(block) = queue.pop() {
        let mut state = entry[block];
        for index in blocks.ranges[block].clone() {
            let ins = &blocks.insns[index];
            match ins.flow_control() {
                FlowControl::Return => byte |= state & BYTE != 0,
                FlowControl::Call | FlowControl::IndirectCall => {
                    state = if no_rax[index] { state } else { FOREIGN };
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
                    state = OWN;
                } else if register == Register::AX {
                    // A result of 16 bits, or a value on the way to a `setcc`.
                    state = if state == OWN { OWN } else { FOREIGN };
                } else if state & FOREIGN != 0 {
                    state = state & !FOREIGN | BYTE;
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
    byte
}
