/*
 * xref — Ultra blazing fast cross-references of an x86-64 ELF binary
 * Copyright (c) 2026 Alexander Panasenko
 *
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Stack bookkeeping instructions (prologue pushes, `rsp` adjustments) and register/memory moves.

use std::fmt::Write;

use iced_x86::{FlowControl, Instruction, Mnemonic, OpKind, Register};

use super::{FnCtx, assign};
use crate::cfg::Block;
use crate::expr::{CALLEE_SAVED, IGNORED, State};
use crate::source::location_at;

pub(super) fn step_stack(
    ctx: &FnCtx<'_>,
    state: &mut State,
    instruction: &Instruction,
    lines: &mut Vec<String>,
) -> bool {
    let mnemonic = instruction.mnemonic();
    let dst = instruction.op0_register().full_register();
    if ctx.ssa.stack.saves.contains(&instruction.ip()) {
        return true;
    }
    if IGNORED.contains(&mnemonic)
        || crate::scan::is_filler(instruction)
        || (mnemonic == Mnemonic::Mov
            && dst == Register::RBP
            && instruction.op1_register().full_register() == Register::RSP)
    {
        return true;
    }
    // `lea rsp, [rbp+N]` and `mov rsp, rbp` restore rsp in an epilogue, as `add rsp, N` does.
    let from_rbp = mnemonic == Mnemonic::Mov && instruction.op1_register().full_register() == Register::RBP;
    if mnemonic == Mnemonic::Pop
        || ((matches!(mnemonic, Mnemonic::Add | Mnemonic::Sub | Mnemonic::Lea) || from_rbp) && dst == Register::RSP)
    {
        if !state.in_prologue && crate::abi::ptr() == 4 && crate::i386::outgoing::allocate(state, instruction) {
            return true;
        }
        state.in_prologue = false;
        state.pushed.clear();
        state.outgoing.clear();
        state.allocated = false;
        // What 64-bit code has pushed stands above the room that it makes now.
        if let Some(&sp) = ctx.ssa.stack.sp_behind.get(&instruction.ip()) {
            state.waiting.retain(|&at, _| at >= sp);
        }
        return true;
    }
    if mnemonic == Mnemonic::Push {
        if !(state.in_prologue
            && instruction.op0_kind() == OpKind::Register
            && (CALLEE_SAVED.contains(&dst) || dst == Register::RAX))
        {
            state.in_prologue = false;
            let mut val = ctx.op(state, instruction, 0);
            let stack = &ctx.ssa.stack;
            if let Some(place) = crate::i386::outgoing::passed_late(ctx, state, instruction, &val) {
                let number = stack.passed.number_of(instruction.ip()).map(|start| start - stack.frame_sp);
                let name = crate::stack_numbers::name_at(stack, place - stack.frame_sp, number);
                lines.push(format!("{name} = {val};"));
                val = name;
            }
            if let Some(&place) = ctx.ssa.stack.sp_behind.get(&instruction.ip()) {
                state.waiting.insert(place, val.clone());
            }
            state.pushed.push(val);
        }
        return true;
    }
    state.in_prologue = false;
    false
}

/// `*(f64 *)` / `*(f32 *)` for the destination of a scalar SSE store (`movsd`/`movss` to memory).
pub(super) fn sse_store_lhs(instruction: &Instruction, lhs: String) -> String {
    let ty = match instruction.mnemonic() {
        Mnemonic::Movsd | Mnemonic::Vmovsd => "f64",
        Mnemonic::Movss | Mnemonic::Vmovss => "f32",
        _ if crate::fpu::is_x87(instruction) => {
            let ty = crate::fpu::lift::memory_type(instruction.memory_size());
            return ty.map_or_else(|| lhs.clone(), |ty| crate::fpu::lift::typed(&lhs, ty));
        }
        _ => return lhs,
    };
    if instruction.op0_kind() != OpKind::Memory
        || instruction.op1_kind() != OpKind::Register
        || !crate::float_alu::is_xmm_register(instruction.op1_register())
    {
        return lhs;
    }
    lhs.strip_prefix("*(u64 *)")
        .map(|rest| format!("*({ty} *){rest}"))
        .or_else(|| lhs.strip_prefix("((u64 *)").map(|rest| format!("(({ty} *){rest}")))
        .unwrap_or(lhs)
}

/// `movsx rax, sil` is `(i8)value`, and `movsx eax, sil` keeps the 32 bits of it: a reader of the whole
/// register sees zeros above them (#483).
fn sign_extended(ctx: &FnCtx<'_>, ins: &Instruction, ins_idx: usize, value: String) -> String {
    if !matches!(ins.mnemonic(), Mnemonic::Movsx | Mnemonic::Movsxd) {
        return value;
    }
    if let (OpKind::Register, Some(number)) = (ins.op1_kind(), crate::carry_cond::parse_const_u64(&value, 64)) {
        // A constant has its sign in the bits that are moved.
        let above = 64 - 8 * u32::try_from(ins.op1_register().size().min(8)).unwrap_or(8);
        let number = ((number << above).cast_signed() >> above).cast_unsigned();
        return crate::expr::num(if ins.op0_register().size() == 4 { number & 0xffff_ffff } else { number });
    }
    // A stack slot has no type of its own at the load (#532).
    let source = match ins.op1_kind() {
        OpKind::Register => ins.op1_register().size(),
        _ if crate::brackets::is_one(&value) && !value.starts_with(['*', '(']) => ins.memory_size().size(),
        _ => 0,
    };
    let value = match source {
        size @ (1 | 2 | 4) if size < ins.op0_register().size() && value.parse::<u64>().is_err() => {
            let cast = format!("(i{})", size * 8);
            let value = crate::c_types::stored(&value, size * 8).to_owned();
            // An unsigned byte or word has no sign to extend.
            let small = size == 4 && (value.starts_with("*(u8 *)") || value.starts_with("*(u16 *)"));
            if value.starts_with(&cast) || (small && !value.contains(' ')) {
                value
            } else {
                format!("{cast}{}", crate::cond::wrap_term(&value))
            }
        }
        _ => value,
    };
    let read = ctx.ssa.metas[ins_idx].def_web.map_or(0, |web| ctx.ssa.webs[web].max_read_bytes);
    if ins.op0_register().size() == 4 && read > 4 && value.parse::<u64>().is_err() {
        return format!("(u32){}", crate::cond::wrap_term(&value));
    }
    value
}

/// Whether the code loads numbers of 2 bytes and more, or a byte of each, with an index from the address that the
/// instruction `ins_idx` makes: a table, whatever its first bytes look like.
fn has_numbers(ctx: &FnCtx<'_>, ins_idx: usize) -> bool {
    let Some(web) = ctx.ssa.metas[ins_idx].def_web else { return false };
    let reads = |at: usize| {
        let ins = &ctx.ssa.insns[at];
        let (base, index) = (ins.memory_base(), ins.memory_index());
        index != Register::None
            && ins.mnemonic() != Mnemonic::Lea
            // A byte of each number.
            && (ins.memory_size().size() > 1 || ins.memory_index_scale() > 1)
            && [base, index].into_iter().any(|register| ctx.ssa.metas[at].web_of_read(register) == Some(web))
    };
    // Another value of the variable can be the address of the table: then only the ways from here count.
    if ctx.ssa.webs[web].defs.iter().all(|&at| crate::scan::lea_address(&ctx.ssa.insns[at]).is_some()) {
        return (0..ctx.ssa.insns.len()).any(reads);
    }
    // Not over a call: `error(1, 0, "setgid")` does not come back, and nothing here says so.
    let calls = |at: usize| matches!(ctx.ssa.insns[at].flow_control(), FlowControl::Call | FlowControl::IndirectCall);
    let (mut open, mut seen) = (vec![ins_idx], std::collections::HashSet::new());
    while let Some(at) = open.pop() {
        for next in behind(ctx, at) {
            if reads(next) {
                return true;
            }
            if ctx.ssa.metas[next].def_web != Some(web) && !calls(next) && seen.insert(next) {
                open.push(next);
            }
        }
    }
    false
}

/// The instructions that can run right behind the one at `at`.
fn behind(ctx: &FnCtx<'_>, at: usize) -> Vec<usize> {
    let ins = &ctx.ssa.insns[at];
    let place = |ip: u64| ctx.ssa.ip_to_idx.get(&ip).copied();
    let target = crate::scan::branch_target(ins).and_then(place);
    match ins.flow_control() {
        FlowControl::Return | FlowControl::Exception | FlowControl::Interrupt => Vec::new(),
        FlowControl::UnconditionalBranch => target.into_iter().collect(),
        FlowControl::IndirectBranch => {
            let table = ctx.tables.iter().find(|table| table.jumps_at(ins.ip()));
            table.into_iter().flat_map(|table| &table.arms).filter_map(|&arm| place(arm)).collect()
        }
        FlowControl::ConditionalBranch => target.into_iter().chain(place(ins.next_ip())).collect(),
        _ => place(ins.next_ip()).into_iter().collect(),
    }
}

pub(super) fn step_move(
    ctx: &FnCtx<'_>,
    state: &mut State,
    ins: &Instruction,
    ins_idx: usize,
    dst_reg: Option<Register>,
    block: &mut Block,
) {
    let src_ro = (ins.mnemonic() == Mnemonic::Mov && ins.op1_kind() == OpKind::Register)
        .then(|| state.rodata_ptrs.get(&ins.op1_register().full_register()).copied())
        .flatten();
    // `movzx eax, ax` leaves nothing above the word (#539).
    let from = if ins.mnemonic() == Mnemonic::Movzx {
        let text = ctx.exact_op(state, ins, 1);
        let bits = u8::try_from(ins.op1_register().size() * 8).unwrap_or(64);
        let negative = ins.op1_kind() == OpKind::Register && ctx.types.is_negative(&text);
        // `mov eax, -18; movzx eax, al`: GCC writes the constant with its sign.
        let constant = (ins.op1_kind() == OpKind::Register && bits < 64)
            .then(|| crate::carry_cond::parse_const_u64(&text, 64))
            .flatten();
        match constant {
            Some(value) => crate::expr::num(value & ((1 << bits) - 1)),
            None if negative => crate::c_types::fit(&text, bits),
            None => text,
        }
    } else {
        ctx.op(state, ins, 1)
    };
    let (rhs, prev_len) = (sign_extended(ctx, ins, ins_idx, from), block.stmts.len());
    let sums = ins.mnemonic() == Mnemonic::Lea && ins.op0_register().size() == 8;
    let rhs = if sums { ctx.types.computed(&rhs) } else { rhs };
    let numbers = rhs.starts_with('"') && has_numbers(ctx, ins_idx);
    let table = crate::scan::lea_address(ins).filter(|_| numbers);
    let rhs = table.map_or(rhs, |place| format!("{place:#x}"));
    let named = crate::i386::outgoing::named(ctx, state, ins, &rhs);
    if named.is_none() {
        crate::i386::outgoing::put(ctx, state, ins, &rhs);
    }
    if crate::stack_numbers::patch_pushed(state, ins, &rhs) {
        return;
    }
    let _ = assign(ctx, state, ins, ins_idx, rhs, &mut block.stmts);
    if let Some(name) = named {
        crate::i386::outgoing::put(ctx, state, ins, &name);
    }
    if let (Some(r), Some(place)) = (dst_reg, src_ro) {
        state.rodata_ptrs.insert(r, place);
    } else if let Some(place) = crate::scan::lea_address(ins).filter(|&place| {
        let named = ctx.image.function_at(place).is_some() || ctx.image.slot(place).is_some();
        !named && location_at(ctx.locations, place).is_none()
    }) {
        if let Some(r) = dst_reg {
            state.rodata_ptrs.insert(r, place);
        }
        if block.stmts.len() > prev_len
            && let Some((preview, false)) = ctx.image.rodata_preview(place)
            && let Some(last) = block.stmts.last_mut()
        {
            let short = if preview.len() > 32 { format!("{}...", &preview[..32]) } else { preview };
            let _ = write!(last, " /* rodata preview: {short:?} */");
        }
    }
}
