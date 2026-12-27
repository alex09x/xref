/*
 * XRef — how many low bits of a register a value can set
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! `cmp edi, 5` reads half of `rdi`. A listing that prints the whole variable there says the same only when
//! the upper half is 0 (#523). A write of 32 bits clears it, `movzx` clears all above the byte, and an
//! `and` with a constant all above its top bit.

use iced_x86::{Instruction, Mnemonic, OpKind, Register};

use crate::ssa_webs::SsaCfg;

/// The bits that `value` needs.
fn length(value: u64) -> u8 {
    u8::try_from(64 - value.leading_zeros()).unwrap_or(64)
}

/// Whether `register` is the second byte of another one (`ah`).
pub const fn is_high(register: Register) -> bool {
    matches!(register, Register::AH | Register::BH | Register::CH | Register::DH)
}

fn bits_of(register: Register) -> u8 {
    u8::try_from(register.size() * 8).unwrap_or(64)
}

/// How many low bits `ins` can set in the register of a variable; `known` is the same for the variable
/// that it copies.
pub fn written(ins: &Instruction, register: Register, known: &dyn Fn() -> Option<u8>) -> u8 {
    if crate::sig::zero_idiom_reg(ins) == Some(register) {
        return 0;
    }
    let target = ins.op0_register();
    if ins.op0_kind() != OpKind::Register || target.full_register() != register {
        // `mul`, `div`, `cdq` and calls: `rax` and `rdx` without an operand.
        let narrow = matches!(ins.mnemonic(), Mnemonic::Mul | Mnemonic::Div | Mnemonic::Imul | Mnemonic::Idiv);
        return if narrow && ins.op_count() == 1 && crate::wide_alu::op_byte_width(ins) == 4 { 32 } else { 64 };
    }
    let whole = bits_of(target);
    if whole < 32 {
        // The rest stays as it was, which another definition of the variable has set.
        return if is_high(target) { 16 } else { whole };
    }
    let source = match ins.op1_kind() {
        OpKind::Register => bits_of(ins.op1_register()),
        OpKind::Memory => u8::try_from(ins.memory_size().size() * 8).unwrap_or(64),
        _ => 64,
    };
    let last = ins.op_count().saturating_sub(1);
    let constant = matches!(
        ins.op_kind(last),
        OpKind::Immediate8
            | OpKind::Immediate32
            | OpKind::Immediate64
            | OpKind::Immediate8to32
            | OpKind::Immediate8to64
            | OpKind::Immediate32to64
    )
    .then(|| ins.immediate(last) & (u64::MAX >> (64 - u32::from(whole))));
    match (ins.mnemonic(), constant) {
        (Mnemonic::Movzx, _) => source,
        (Mnemonic::Mov | Mnemonic::And, Some(value)) => length(value),
        (Mnemonic::Mov, None) if ins.op1_kind() == OpKind::Register => known().map_or(whole, |bits| bits.min(whole)),
        // The processor takes the count modulo the width.
        (Mnemonic::Shr, Some(places)) => whole - u8::try_from(places & u64::from(whole - 1)).unwrap_or(0),
        _ => whole,
    }
}

/// For each variable, how many low bits its values can set.
pub fn of_webs(ssa: &SsaCfg) -> Vec<u8> {
    let mut bits = vec![0u8; ssa.webs.len()];
    let mut changed = true;
    while changed {
        changed = false;
        for (index, web) in ssa.webs.iter().enumerate() {
            let own = web.is_param.is_some() || web.init_from_arg.is_some() || web.defs.is_empty();
            let defined = web.defs.iter().map(|&at| {
                let ins = &ssa.insns[at];
                let copied = || ssa.metas[at].web_of_read(ins.op1_register()).map(|web| bits[web]);
                written(ins, web.reg, &copied)
            });
            let widest = if own { 64 } else { defined.max().unwrap_or(64) };
            if widest > bits[index] {
                (bits[index], changed) = (widest, true);
            }
        }
    }
    bits
}
