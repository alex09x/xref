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

use iced_x86::Instruction;

use super::FnCtx;
use crate::callee_meta::describe_callee;
use crate::calls::call_expr;
use crate::expr::State;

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
    let regs = crate::outgoing::registers(state, &meta.call_arg_regs);
    state.stack_args = crate::outgoing::args(ctx, state, instruction, (regs.len(), meta.call_arg_regs.len()));
    let (target, call) = call_expr(ctx.image, ctx.locations, ctx.runtime, state, instruction, Some(regs));
    push_callee_note(ctx, state, target, lines);
    push_dispatch_note(ctx, instruction, target, lines);
    call
}
