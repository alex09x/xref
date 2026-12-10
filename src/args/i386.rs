/*
 * XRef — the arguments of a 32-bit x86 call site, by the callee's convention (#349)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Starting with v0.13.0 `args` reads a 32-bit x86 call site as the i386 conventions pass
//! arguments: the values pushed (or stored at `[esp+N]`) before the call, in order. `ecx` and
//! `edx` are arguments only when the callee reads them first (fastcall, thiscall). After a cdecl
//! call the caller's `add esp, N` pops N / 4 arguments: the stack slots past those are not the
//! call's.

use iced_x86::{Instruction, Mnemonic, OpKind, Register};

use crate::image::Image;

/// `snapshot` without the register values the callee of `call` does not read and, when `after` is
/// the caller's `add esp, N`, without the stack slots past N / 4.
pub fn trim(image: &Image, call: &Instruction, after: Option<&Instruction>, snapshot: &mut Vec<String>) {
    // An import thunk tells nothing of the import's arguments: its callee is unknown (#374).
    let callee = crate::graph::call_target(image, call)
        .filter(|&t| crate::pe::thunks::thunk_import(image, t).is_none())
        .and_then(|t| image.function_at(t).filter(|f| f.start == t));
    let sig = callee.as_ref().map(|f| crate::sig::fn_sig(image, f));
    let regs = sig.as_ref().map(|s| s.regs.clone()).unwrap_or_default();
    snapshot.retain(|item| {
        [Register::RCX, Register::RDX]
            .into_iter()
            .all(|r| regs.contains(&r) || !item.starts_with(&format!("{}=", crate::expr::reg_name(r))))
    });
    // A known callee reads as many stack slots as its signature: a slot stored for an earlier
    // call is not this one's.
    if let (Some(sig), Some(f)) = (sig, callee) {
        let count = crate::i386::conv::stack_arg_count(image, &f, &sig);
        retain_slots(snapshot, u64::try_from(count).unwrap_or(u64::MAX));
    }
    if let Some(add) = after
        && add.mnemonic() == Mnemonic::Add
        && add.op0_kind() == OpKind::Register
        && add.op0_register().full_register() == Register::RSP
        && let Some(popped) = crate::scan::immediates(add).next()
    {
        retain_slots(snapshot, popped / crate::abi::ptr_u64());
    }
}

/// `snapshot` without the stack slots `stack{k}` from `count` on.
fn retain_slots(snapshot: &mut Vec<String>, count: u64) {
    snapshot.retain(|item| {
        item.strip_prefix("stack")
            .and_then(|rest| rest.split('=').next())
            .and_then(|k| k.parse::<u64>().ok())
            .is_none_or(|k| k < count)
    });
}
