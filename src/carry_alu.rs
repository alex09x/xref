/*
 * xref — Ultra blazing fast cross-references of an x86-64 ELF binary
 * Copyright (c) 2026 Alexander Panasenko
 *
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Carry/borrow (`add`, `sub`, `adc`, `sbb`) and partial-flag unary (`inc`, `dec`, `not`, `bswap`)
//! pseudo-C lifting with width-aware `CF`/`OF` propagation and pre-mutation snapshotting.

use iced_x86::{ConditionCode, FlowControl, Instruction, Mnemonic, OpKind, RflagsBits};

use crate::bit_ops::{STATUS, shifted_out, shifts_by_zero};
use crate::c_step::{FnCtx, assign};
use crate::cfg::Block;
use crate::expr::{BIN_OPS, FlagOp, Flags, State, UNARY_OPS, cond_expr, wrap_unary};
use crate::idents::{has_ident, replace_ident};
use crate::inlined_calls::read_later;
use crate::scan::branch_target;
use crate::simplify::{addend, grouped, simplify_linear};
use crate::wide_alu::{op_byte_width, wrap_atom};

/// Instructions (beyond `MOVES`) that leave `CF` intact.
pub const KEEPS_CF: &[Mnemonic] = &[
    Mnemonic::Push,
    Mnemonic::Pop,
    Mnemonic::Inc,
    Mnemonic::Dec,
    Mnemonic::Not,
    Mnemonic::Bswap,
    Mnemonic::Xchg,
    Mnemonic::Cqo,
    Mnemonic::Cdq,
    Mnemonic::Cdqe,
    Mnemonic::Cwde,
    Mnemonic::Cbw,
    Mnemonic::Cwd,
];

/// The flags that a condition or a carry reads.
const CARRY_AND_REST: u32 = STATUS & !RflagsBits::AF;

/// The flags of `alive` that are still there behind `ins`.
fn left_behind(ins: &Instruction, alive: u32) -> u32 {
    if shifts_by_zero(ins) {
        return alive;
    }
    if matches!(
        ins.flow_control(),
        FlowControl::Return
            | FlowControl::Call
            | FlowControl::IndirectCall
            | FlowControl::Interrupt
            | FlowControl::Exception
    ) {
        return 0;
    }
    alive & !ins.rflags_modified()
}

fn push_insn_writes(ctx: &FnCtx<'_>, k: usize, webs: &mut Vec<String>, mem: &mut bool) {
    let ki = &ctx.ssa.insns[k];
    if ki.op0_kind() == OpKind::Memory && !matches!(ki.mnemonic(), Mnemonic::Cmp | Mnemonic::Test | Mnemonic::Lea) {
        *mem = true;
    }
    for wid in [ctx.ssa.metas[k].def_web, ctx.ssa.metas[k].rdx_def_web].into_iter().flatten() {
        let wn = &ctx.ssa.webs[wid].name;
        if !wn.is_empty() && !webs.iter().any(|x| x == wn) {
            webs.push(wn.clone());
        }
    }
}

fn classify_flag_reader(ins: &Instruction, alive: u32, is_sub: bool, cf: &mut bool, ovf: &mut bool) {
    let cc = ins.condition_code();
    let read = ins.rflags_read() & alive;
    *cf |= read & RflagsBits::CF != 0;
    *ovf |= read & RflagsBits::OF != 0 && (is_sub || matches!(cc, ConditionCode::o | ConditionCode::no));
}

fn scan_succ_flags(ctx: &FnCtx<'_>, start_ip: u64, mut alive: u32, is_sub: bool, (cf, ovf): (&mut bool, &mut bool)) {
    let Ok(mut k) = ctx.ssa.insns.binary_search_by_key(&start_ip, Instruction::ip) else { return };
    let blk = ctx.ssa.metas[k].block;
    while k < ctx.ssa.insns.len() && ctx.ssa.metas[k].block == blk {
        let ki = &ctx.ssa.insns[k];
        classify_flag_reader(ki, alive, is_sub, cf, ovf);
        alive = left_behind(ki, alive);
        if alive == 0 {
            break;
        }
        k += 1;
    }
}

/// The flags of `ins_idx` that an instruction reads later, the variables that change before they are
/// gone, with this instruction and without it, and whether memory does.
fn flag_lifetime_mutations(ctx: &FnCtx<'_>, ins_idx: usize) -> (u32, Vec<String>, Vec<String>, bool) {
    let (mut alive, mut k) = (CARRY_AND_REST, ins_idx + 1);
    let (mut all_mut, mut later_mut, mut mem) = (Vec::new(), Vec::new(), false);
    push_insn_writes(ctx, ins_idx, &mut all_mut, &mut mem);
    let blk = ctx.ssa.metas[ins_idx].block;
    while k < ctx.ssa.insns.len() && ctx.ssa.metas[k].block == blk {
        let ki = &ctx.ssa.insns[k];
        alive = left_behind(ki, alive);
        if alive == 0 {
            break;
        }
        push_insn_writes(ctx, k, &mut all_mut, &mut mem);
        push_insn_writes(ctx, k, &mut later_mut, &mut mem);
        k += 1;
    }
    (read_later(ctx.ssa, ins_idx), all_mut, later_mut, mem)
}

pub fn bin_flag_needs(ctx: &FnCtx<'_>, ins_idx: usize, is_sub: bool) -> (bool, bool, Vec<String>, Vec<String>, bool) {
    let (mut cf, mut ovf, mut alive, mut mem) = (false, false, CARRY_AND_REST, false);
    let (mut all_mut, mut later_mut) = (Vec::new(), Vec::new());
    push_insn_writes(ctx, ins_idx, &mut all_mut, &mut mem);
    let blk = ctx.ssa.metas[ins_idx].block;
    let mut k = ins_idx + 1;
    while k < ctx.ssa.insns.len() && ctx.ssa.metas[k].block == blk {
        let ki = &ctx.ssa.insns[k];
        classify_flag_reader(ki, alive, is_sub, &mut cf, &mut ovf);
        alive = left_behind(ki, alive);
        if alive == 0 {
            break;
        }
        push_insn_writes(ctx, k, &mut all_mut, &mut mem);
        push_insn_writes(ctx, k, &mut later_mut, &mut mem);
        k += 1;
    }
    if alive != 0 {
        let last = &ctx.ssa.insns[k - 1];
        if matches!(last.flow_control(), FlowControl::Next | FlowControl::ConditionalBranch) {
            scan_succ_flags(ctx, last.next_ip(), alive, is_sub, (&mut cf, &mut ovf));
        }
        if matches!(last.flow_control(), FlowControl::UnconditionalBranch | FlowControl::ConditionalBranch)
            && let Some(bt) = branch_target(last)
        {
            scan_succ_flags(ctx, bt, alive, is_sub, (&mut cf, &mut ovf));
        }
    }
    (cf, ovf, all_mut, later_mut, mem)
}

pub fn is_dirty(expr: &str, webs: &[String], mem: bool) -> bool {
    (mem && expr.contains('*')) || webs.iter().any(|w| has_ident(expr, w))
}

fn cast_u(expr: &str, bits: u8) -> String {
    let pfx = format!("(u{bits})");
    if expr.starts_with(&pfx) { expr.to_owned() } else { format!("{pfx}{}", wrap_atom(expr)) }
}

/// `lhs op rhs` as text. An operand may be a bare sum (`lea` yields `arg_1 - 1`), so it is grouped
/// wherever the operator would otherwise take only its nearest term (#432).
fn fmt_bin_expr(lhs: &str, op: &str, rhs: &str) -> String {
    let lhs = if matches!(op, "+" | "-") { addend(lhs) } else { grouped(lhs) };
    let rhs = &if op == "+" { addend(rhs) } else { grouped(rhs) };
    let raw = rhs
        .strip_prefix('-')
        .filter(|_| op == "+")
        .map_or_else(|| format!("({lhs} {op} {rhs})"), |neg| format!("({lhs} - {neg})"));
    simplify_linear(&raw)
}

/// What `add [rdi], al` leaves in memory, for the flags: the sum of what stands there now is another one.
fn stored(ctx: &FnCtx<'_>, state: &mut State, ins: &Instruction, assigned: Option<&String>) -> Option<String> {
    // `or dh, dl` leaves the flags of the second byte of the variable.
    let high = ins.op0_kind() == OpKind::Register && crate::widths::is_high(ins.op0_register());
    (ins.op0_kind() == OpKind::Memory && assigned.is_none() || high).then(|| ctx.op(state, ins, 0))
}

/// `text` for the flags of an instruction of `bits` bits, which say nothing of what stands above.
fn tested(ctx: &FnCtx<'_>, bits: u8, text: String) -> String {
    if ctx.types.is_wide(&text, bits) { crate::c_types::fit(&text, bits) } else { text }
}

/// `text`, which an instruction computes in `bits` bits.
fn computed(ctx: &FnCtx<'_>, bits: u8, text: String) -> String {
    if bits == 64 { ctx.types.computed(&text) } else { text }
}

/// Whether `text` is a variable with the type of a pointer, a sum with one, or a choice of one.
pub fn is_pointer(ctx: &FnCtx<'_>, text: &str) -> bool {
    let inner = crate::brackets::trim_parens(text);
    if let Some((_, one, other)) = crate::brackets::choice(inner) {
        return is_pointer(ctx, one) || is_pointer(ctx, other);
    }
    let mut start = 0;
    for (at, operator) in crate::brackets::operators(inner) {
        if !matches!(operator, "+" | "-") {
            return false;
        }
        if ctx.types.declared_type(&inner[start..at]).is_some_and(|ty| ty.ends_with('*')) {
            return true;
        }
        start = at + operator.len() + 2;
    }
    inner.get(start..).and_then(|last| ctx.types.declared_type(last)).is_some_and(|ty| ty.ends_with('*'))
}

/// `((u8 *)ptr_1)[ptr_2]` with the index as a number: the variable can also be a pointer elsewhere.
pub fn subscript(ctx: &FnCtx<'_>, mut text: String) -> String {
    // `*(u32 *)(ptr_2 + slot_0 * 4)`: the place on the stack has an address somewhere else.
    let mut from = 0;
    while let Some(at) = text.get(from..).and_then(|rest| rest.find(" * ")).map(|at| from + at) {
        let name = text[..at].rfind(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).map_or(0, |before| before + 1);
        let pointer = ctx.types.declared_type(&text[name..at]).is_some_and(|ty| ty.ends_with('*'));
        if pointer {
            text.insert_str(name, "(usize)");
        }
        from = at + 3 + if pointer { "(usize)".len() } else { 0 };
    }
    let parts = text.strip_suffix(']').and_then(|text| text.rsplit_once(")["));
    match parts.filter(|(_, index)| is_pointer(ctx, index)) {
        // `ptr_2 + 1` adds one element to a number, and the cast takes the first operand.
        Some((array, index)) => {
            let first = crate::brackets::operators(index).next().map(|(at, _)| &index[..at]);
            let index = match first.filter(|first| is_pointer(ctx, first)) {
                Some(_) => format!("(usize){index}"),
                None => as_address(index),
            };
            format!("{array})[{index}]")
        }
        None => text,
    }
}

/// `text`, a pointer, as a number.
pub fn as_address(text: &str) -> String {
    let whole = crate::brackets::operators(text).next().is_none();
    if whole { format!("(usize){text}") } else { format!("(usize)({text})") }
}

pub fn step_bin(ctx: &FnCtx<'_>, state: &mut State, ins: &Instruction, ins_idx: usize, block: &mut Block) -> bool {
    let m = ins.mnemonic();
    let Some((_, op)) = BIN_OPS.iter().find(|(bm, _)| *bm == m) else { return false };
    let base = u32::from(ins.op_count() == 3);
    // What a shift to the right brings down depends on the width.
    let down = matches!(m, Mnemonic::Shr | Mnemonic::Sar);
    let (mut lhs, mut rhs) = (ctx.op(state, ins, base), ctx.op(state, ins, base + 1));
    let bits = u8::try_from(op_byte_width(ins) * 8).unwrap_or(64);
    if down {
        lhs = ctx.types.moved_down(&lhs, m == Mnemonic::Sar, bits, &rhs);
    } else {
        // The low bits of a sum come from the low bits of its parts.
        for bits in [8, 16, 32].into_iter().filter(|&bits| bits >= op_byte_width(ins) * 8) {
            lhs = crate::c_types::stored(&lhs, bits).into();
            rhs = crate::c_types::stored(&rhs, bits).into();
        }
    }
    // C has no bit operations for a pointer, `(usize)ptr_1 & 7`, multiplies none and adds no two.
    if !matches!(m, Mnemonic::Add | Mnemonic::Sub) && is_pointer(ctx, &lhs) {
        lhs = as_address(&lhs);
    }
    let number = match m {
        Mnemonic::And | Mnemonic::Or | Mnemonic::Xor | Mnemonic::Imul => true,
        Mnemonic::Add => is_pointer(ctx, &lhs),
        Mnemonic::Sub => !is_pointer(ctx, &lhs),
        _ => false,
    };
    if number && is_pointer(ctx, &rhs) {
        rhs = as_address(&rhs);
    }
    let expr = fmt_bin_expr(&lhs, op, &rhs);
    let expr = if down { expr } else { computed(ctx, bits, expr) };
    let fop = FlagOp::from_bin_width(m, bits);
    if !matches!(m, Mnemonic::Add | Mnemonic::Sub) {
        let shifted = matches!(m, Mnemonic::Shl | Mnemonic::Shr | Mnemonic::Sar);
        if shifts_by_zero(ins) {
            // A shift by 0 changes neither the value nor the flags.
            let _ = assign(ctx, state, ins, ins_idx, lhs, &mut block.stmts);
            return true;
        }
        let carry = (shifted && bin_flag_needs(ctx, ins_idx, false).0)
            .then(|| shifted_out(ins, &lhs, u64::from(bits), &mut block.stmts));
        let emitted = assign(ctx, state, ins, ins_idx, expr.clone(), &mut block.stmts);
        let left = stored(ctx, state, ins, emitted.as_ref()).or(emitted).unwrap_or(expr);
        let mut flags = Flags::arith_width(fop, bits, tested(ctx, bits, left), lhs, rhs);
        flags.carry = carry;
        state.flags = Some(flags);
        return true;
    }
    let is_sub = m == Mnemonic::Sub;
    let (reads_cf, reads_ovf, all_mut, later_mut, mem_mut) = bin_flag_needs(ctx, ins_idx, is_sub);
    // A memory destination (including a named stack slot, which has no `*`) is overwritten by this
    // instruction, so flags must read its value from before the write (#117).
    let dest_mem = ins.op0_kind() == OpKind::Memory;
    let lhs_dirty = |expr: &str| dest_mem || is_dirty(expr, &all_mut, mem_mut);
    let (mut safe_l, mut safe_r, mut swap_add) = (lhs, rhs, false);
    if !is_sub
        && reads_cf
        && !reads_ovf
        && lhs_dirty(&safe_l)
        && !is_dirty(&safe_r, &all_mut, mem_mut)
        && !safe_r.starts_with('-')
    {
        swap_add = true;
    } else if reads_cf || reads_ovf {
        if lhs_dirty(&safe_l) {
            let lv = format!("lhs_{:x}", ins.ip());
            block.stmts.push(format!("u{bits} {lv} = {};", cast_u(&safe_l, bits)));
            safe_l = lv;
        }
        if (is_sub || reads_ovf) && is_dirty(&safe_r, &all_mut, mem_mut) {
            let rv = format!("rhs_{:x}", ins.ip());
            block.stmts.push(format!("u{bits} {rv} = {};", cast_u(&safe_r, bits)));
            safe_r = rv;
        }
    }
    let em = assign(ctx, state, ins, ins_idx, expr, &mut block.stmts);
    let pm = ctx.ssa.metas[ins_idx].partial_merge;
    let left = stored(ctx, state, ins, em.as_ref());
    let flag_lhs = match em {
        _ if left.is_some() => left.unwrap_or_default(),
        Some(w) if !is_dirty(&w, &later_mut, mem_mut) => {
            if let Some(b) = pm {
                format!("(u{b}){w}")
            } else {
                w
            }
        }
        _ => fmt_bin_expr(&safe_l, op, &safe_r),
    };
    let flag_lhs = tested(ctx, bits, flag_lhs);
    let (ovf_a, ovf_b) = if swap_add { (safe_r, safe_l) } else { (safe_l, safe_r) };
    let signed = match (is_sub, bits) {
        (true, _) => ctx.types.signed(&ovf_a, &ovf_b, bits),
        // The carry of a sum compares it with an operand.
        (false, 64) => ctx.types.signed(&flag_lhs, &ovf_a, bits),
        _ => (false, false),
    };
    state.flags = Some(Flags { signed, ..Flags::arith(fop, flag_lhs, ovf_a, ovf_b) });
    true
}

pub fn step_carry(ctx: &FnCtx<'_>, state: &mut State, ins: &Instruction, ins_idx: usize, block: &mut Block) -> bool {
    let m = ins.mnemonic();
    if !matches!(m, Mnemonic::Adc | Mnemonic::Sbb) {
        return false;
    }
    let mut cf = cond_expr(ConditionCode::b, state.flags.as_ref());
    let sz = op_byte_width(ins);
    let bits = u8::try_from(sz * 8).unwrap_or(64);
    let same_sub = m == Mnemonic::Sbb
        && ins.op0_kind() == OpKind::Register
        && ins.op1_kind() == OpKind::Register
        && ins.op0_register() == ins.op1_register();
    let (mut raw_l, mut raw_r) = (ctx.op(state, ins, 0), ctx.op(state, ins, 1));
    if same_sub {
        // Whatever the register had, only the carry flag counts.
        (raw_l, raw_r) = ("0".to_owned(), "0".to_owned());
    }
    let (read, all_mut, later_mut, mem_mut) = flag_lifetime_mutations(ctx, ins_idx);
    if read != 0 {
        if is_dirty(&cf, &all_mut, mem_mut) {
            let cv = format!("cf_{:x}", ins.ip());
            block.stmts.push(format!("u8 {cv} = {};", wrap_atom(&cf)));
            cf = cv;
        }
        // A memory destination (a named stack slot has no `*`) is overwritten here; keep its old value (#117).
        if !same_sub && (ins.op0_kind() == OpKind::Memory || is_dirty(&raw_l, &all_mut, mem_mut)) {
            let lv = format!("lhs_{:x}", ins.ip());
            block.stmts.push(format!("u{bits} {lv} = {};", cast_u(&raw_l, bits)));
            raw_l = lv;
        }
        if !same_sub && is_dirty(&raw_r, &all_mut, mem_mut) {
            let rv = format!("rhs_{:x}", ins.ip());
            block.stmts.push(format!("u{bits} {rv} = {};", cast_u(&raw_r, bits)));
            raw_r = rv;
        }
    }
    let cfp = wrap_atom(&cf);
    let expr = if same_sub {
        match sz {
            1 => format!("({cf} ? 0xff : 0)"),
            2 => format!("({cf} ? 0xffff : 0)"),
            4 => format!("({cf} ? 0xffffffff : 0)"),
            _ => format!("(-{cfp})"),
        }
    } else {
        let (lhs, rhs) = (wrap_atom(&raw_l), wrap_atom(&raw_r));
        let op = if m == Mnemonic::Adc { "+" } else { "-" };
        let body = if rhs == "0" { format!("({lhs} {op} {cfp})") } else { format!("({lhs} {op} {rhs} {op} {cfp})") };
        if sz == 4 { format!("(u32){body}") } else { computed(ctx, bits, body) }
    };
    let fop = if m == Mnemonic::Adc { FlagOp::Adc(bits) } else { FlagOp::Sbb(bits) };
    let em = assign(ctx, state, ins, ins_idx, expr.clone(), &mut block.stmts);
    let flag_lhs = match em {
        Some(w) if !is_dirty(&w, &later_mut, mem_mut) => w,
        _ => expr,
    };
    state.flags = Some(Flags::carry_op(fop, flag_lhs, raw_l, raw_r, cf));
    true
}

/// Whether the variable that `ins` sets still has the new value where the flags are read.
fn has_new_value(ctx: &FnCtx<'_>, ins: &Instruction, ins_idx: usize, later: &[String], stores: bool) -> bool {
    let web = ctx.ssa.metas[ins_idx].def_web.map(|web| &ctx.ssa.webs[web]);
    ins.op0_kind() == OpKind::Register
        && web.is_some_and(|web| web.total_reads > 0 && !is_dirty(&web.name, later, stores))
}

pub fn step_unary(ctx: &FnCtx<'_>, state: &mut State, ins: &Instruction, ins_idx: usize, block: &mut Block) -> bool {
    let m = ins.mnemonic();
    let Some(&(_, pre, post)) = UNARY_OPS.iter().find(|(u, _, _)| *u == m) else { return false };
    let source = u32::from(ins.op_count() > 1);
    let counts = matches!(m, Mnemonic::Bswap | Mnemonic::Popcnt);
    let mut val = if counts { ctx.exact_op(state, ins, source) } else { ctx.op(state, ins, source) };
    if matches!(m, Mnemonic::Neg | Mnemonic::Not) && is_pointer(ctx, &val) {
        val = as_address(&val);
    }
    let pre = if m == Mnemonic::Bswap && op_byte_width(ins) == 4 { "__builtin_bswap32(" } else { pre };
    if matches!(m, Mnemonic::Not | Mnemonic::Bswap) {
        if let Some(wid) = ctx.ssa.metas[ins_idx].def_web {
            let wn = &ctx.ssa.webs[wid].name;
            if let Some(f) = state.flags.as_mut()
                && !wn.is_empty()
                && (has_ident(&f.lhs, wn)
                    || has_ident(&f.rhs, wn)
                    || f.carry.as_deref().is_some_and(|c| has_ident(c, wn))
                    || f.ovf.as_ref().is_some_and(|(a, b)| has_ident(a, wn) || has_ident(b, wn)))
            {
                let pv = format!("pre_{:x}", ins.ip());
                block.stmts.push(format!("u64 {pv} = {wn};"));
                f.lhs = replace_ident(&f.lhs, wn, &pv);
                f.rhs = replace_ident(&f.rhs, wn, &pv);
                if let Some(c) = &mut f.carry {
                    *c = replace_ident(c, wn, &pv);
                }
                if let Some((a, b)) = &mut f.ovf {
                    *a = replace_ident(a, wn, &pv);
                    *b = replace_ident(b, wn, &pv);
                }
            }
        }
        let bits = u8::try_from(op_byte_width(ins) * 8).unwrap_or(64);
        let expr = computed(ctx, bits, wrap_unary(pre, &val, post));
        let _ = assign(ctx, state, ins, ins_idx, expr, &mut block.stmts);
        return true;
    }
    if matches!(m, Mnemonic::Inc | Mnemonic::Dec) {
        let mut prev_cf = cond_expr(ConditionCode::b, state.flags.as_ref());
        let sz = op_byte_width(ins);
        let bits = u8::try_from(sz * 8).unwrap_or(64);
        let (read, all_mut, later_mut, mem_mut) = flag_lifetime_mutations(ctx, ins_idx);
        // The carry flag stays as it was; the zero flag is about the new value.
        if read & RflagsBits::CF != 0 && is_dirty(&prev_cf, &all_mut, mem_mut) {
            let cv = format!("cf_{:x}", ins.ip());
            block.stmts.push(format!("u8 {cv} = {};", wrap_atom(&prev_cf)));
            prev_cf = cv;
        }
        let of_new =
            RflagsBits::CF | if has_new_value(ctx, ins, ins_idx, &later_mut, mem_mut) { RflagsBits::ZF } else { 0 };
        if read & !of_new != 0 && is_dirty(&val, &all_mut, mem_mut) {
            let lv = format!("lhs_{:x}", ins.ip());
            block.stmts.push(format!("u{bits} {lv} = {};", cast_u(&val, bits)));
            val = lv;
        }
        let expr = computed(ctx, bits, wrap_unary(pre, &val, post));
        let em = assign(ctx, state, ins, ins_idx, expr.clone(), &mut block.stmts);
        let pm = ctx.ssa.metas[ins_idx].partial_merge;
        let left = stored(ctx, state, ins, em.as_ref());
        let flag_lhs = match em {
            _ if left.is_some() => left.unwrap_or_default(),
            Some(w) if !is_dirty(&w, &later_mut, mem_mut) => {
                if let Some(b) = pm {
                    format!("(u{b}){w}")
                } else {
                    w
                }
            }
            _ => {
                if bits < 32 {
                    format!("(u{bits}){expr}")
                } else {
                    expr
                }
            }
        };
        state.flags = Some(Flags::inc_dec_width(m, bits, flag_lhs, val, prev_cf));
        return true;
    }
    let bits = u8::try_from(op_byte_width(ins) * 8).unwrap_or(64);
    let expr = computed(ctx, bits, wrap_unary(pre, &val, post));
    let em = assign(ctx, state, ins, ins_idx, expr.clone(), &mut block.stmts);
    // The flags of `neg al` are about a byte, and those of `neg ebx` about the lower half.
    let val = if bits < 64 && ctx.types.is_wide(&val, bits) { crate::c_types::fit(&val, bits) } else { val };
    let left = stored(ctx, state, ins, em.as_ref()).or(em).unwrap_or(expr);
    state.flags = Some(Flags::unary_width(m, bits, left, val));
    true
}
