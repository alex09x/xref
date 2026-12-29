/*
 * xref — Ultra blazing fast cross-references of an x86-64 ELF binary
 * Copyright (c) 2026 Alexander Panasenko
 *
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! What the pseudo-C says next to a call: a note about the callee, the targets of a call through
//! constant records, and the call that a jump to another function makes.

use iced_x86::{Instruction, Register};

use super::FnCtx;
use crate::callee_meta::describe_callee;
use crate::calls::call_expr;
use crate::expr::State;
use crate::pascal::c_names::SlotCall;
use crate::pascal::receiver::Receiver;

/// An indirect call through constant records: `/* targets: {0x1100 (when edi == 3), ...} via record ... */`.
pub(super) fn push_dispatch_note(
    ctx: &FnCtx<'_>,
    instruction: &Instruction,
    target: Option<u64>,
    stmts: &mut Vec<String>,
) {
    if target.is_none()
        && let Some(dispatch) = ctx.dispatches.iter().find(|d| d.ip == instruction.ip())
    {
        stmts.push(format!("/* targets: {} */", crate::vtables::describe(dispatch)));
    }
}

pub(super) fn push_callee_note(ctx: &FnCtx<'_>, state: &mut State, target: Option<u64>, stmts: &mut Vec<String>) {
    if let Some(t) = target
        && !state.noted_callees.contains(&t)
        && let Some(note) = describe_callee(ctx.image, ctx.locations, ctx.runtime, t)
    {
        state.noted_callees.push(t);
        stmts.push(format!("/* {note} */"));
    }
}

/// The call that the jump `instruction` to another function makes, with the notes about it in `lines`.
pub(super) fn tail_call(
    ctx: &FnCtx<'_>,
    state: &mut State,
    instruction: &Instruction,
    ins_idx: usize,
    lines: &mut Vec<String>,
) -> String {
    let meta = &ctx.ssa.metas[ins_idx];
    let regs = limited(ctx, instruction, crate::outgoing::registers(state, &meta.call_arg_regs));
    state.stack_args = crate::outgoing::args(ctx, state, instruction, (regs.len(), meta.call_arg_regs.len()));
    cut_signed(ctx, state, instruction, regs);
    let (target, call) = call_expr(ctx.image, ctx.locations, ctx.runtime, state, instruction, Some(regs));
    push_callee_note(ctx, state, target, lines);
    push_dispatch_note(ctx, instruction, target, lines);
    keep_receiver(ctx, instruction, &call);
    call
}

/// Gives an argument its zeros above 32 bits: C extends the sign of an `i32` for a parameter of 64 bits, and
/// `mov edi, ebx` does not (#624).
pub(super) fn cut_signed(ctx: &FnCtx<'_>, state: &mut State, instruction: &Instruction, regs: &[Register]) {
    let Some(callee) = crate::scan::branch_target(instruction).filter(|_| crate::abi::ptr() == 8) else { return };
    for &register in regs {
        let text = state.reg(register);
        if ctx.types.declared_type(&text) == Some("i32") && crate::passed_bytes::read(ctx.image, callee, register) == 8
        {
            state.set_reg(register, crate::c_types::cast(&text, "u", 32));
        }
    }
}

/// The argument registers `regs` of a call through constant records: no more than its targets read (#528).
pub(super) fn limited<'r>(ctx: &FnCtx<'_>, instruction: &Instruction, regs: &'r [Register]) -> &'r [Register] {
    let dispatch = ctx.dispatches.iter().find(|dispatch| dispatch.ip == instruction.ip());
    let targets = dispatch.map(|dispatch| dispatch.targets.iter().map(|target| target.function));
    let most = targets.and_then(|targets| crate::sig::most_args(ctx.image, targets));
    &regs[..regs.len().min(most.unwrap_or(regs.len()))]
}

/// Remembers whether `call` through a table passes the object that has the table. Two calls that print the
/// same and differ in this say nothing.
pub(super) fn keep_receiver(ctx: &FnCtx<'_>, instruction: &Instruction, call: &str) {
    let Some(&receiver) = ctx.slot_calls.get(&instruction.ip()) else { return };
    let floats = ctx.ssa.call_floats.get(&instruction.ip()).map_or(0, |call| call.args.count_ones() as usize);
    // Windows x64 passes a number for a variable argument twice, and it prints once.
    let floats = (crate::abi::shadow() == 0).then_some(floats);
    let Some((object, offset)) = crate::pascal::c_names::slot_call(call) else { return };
    let mut receivers = ctx.receivers.borrow_mut();
    let known = receivers.entry((object.to_owned(), offset)).or_insert(SlotCall { receiver, floats });
    if known.receiver != receiver {
        known.receiver = Receiver::Unknown;
    }
    known.floats = known.floats.filter(|_| known.floats == floats);
}
