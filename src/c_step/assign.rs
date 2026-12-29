/*
 * xref — Ultra blazing fast cross-references of an x86-64 ELF binary
 * Copyright (c) 2026 Alexander Panasenko
 *
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! The assignment of a lifted value to a variable, a stack slot or memory.

use iced_x86::{Instruction, Mnemonic, OpKind, Register};

use super::{FnCtx, moves};
use crate::expr::{State, mem_expr, stack_name};
use crate::sig::import_arity;
use crate::ssa_cfg::gpr_idx;

/// `rhs` as the register that `instruction` writes holds it, for a place in another expression; `whole` says
/// that the code reads all of the register.
fn held(ctx: &FnCtx<'_>, instruction: &Instruction, whole: bool, rhs: String) -> String {
    // A write to `ah` stands in its place already.
    if crate::widths::is_high(instruction.op0_register()) {
        return rhs;
    }
    let Some(bits) = u8::try_from(instruction.op0_register().size() * 8).ok().filter(|&bits| bits < 64) else {
        return rhs;
    };
    // `eax` has zeros above. An `int` below 0 has not, and a carry goes there when a longer sum takes the
    // parts of this one.
    let extends = || ctx.types.is_negative(&rhs) || ctx.types.wraps(&rhs) || ctx.types.is_call(&rhs);
    let leaves = bits == 32 && whole && extends();
    // A register keeps the low bits of a sum only, which C computes as an `int`.
    // `movsx cx, al` extends the sign to 16 bits, C to 32.
    let longer = bits < 32 && (crate::c_types::is_sum(&rhs) || ctx.types.is_negative(&rhs));
    let cuts = longer || ctx.types.is_wide(&rhs, bits) || leaves;
    if cuts { crate::c_types::fit(&rhs, bits) } else { rhs }
}

/// The variable `name` with `rhs` in its second byte, as `or ah, 0xc` and `mov ah, cl` leave it (#580).
fn with_high(instruction: &Instruction, name: &str, rhs: &str) -> String {
    // `(v & ~0xba00)` for `and ah, 0x45`: the other bytes keep their bits.
    let constant = crate::scan::immediates(instruction).next().map(|bits| bits & 0xff);
    match (instruction.mnemonic(), constant) {
        _ if name == "0" => {}
        (Mnemonic::Or, Some(bits)) => return format!("({name} | {:#x})", bits << 8),
        (Mnemonic::Xor, Some(bits)) => return format!("({name} ^ {:#x})", bits << 8),
        (Mnemonic::And, Some(bits)) => return format!("({name} & ~{:#x})", (!bits & 0xff) << 8),
        _ => {}
    }
    let byte = match crate::carry_cond::parse_const_u64(rhs, 8) {
        Some(0) => return format!("({name} & ~0xff00)"),
        Some(bits) => format!("{:#x}", bits << 8),
        None => format!("((u32)(u8){} << 8)", crate::simplify::grouped(crate::c_types::stored(rhs, 8))),
    };
    if name == "0" { byte } else { format!("(({name} & ~0xff00) | {byte})") }
}

/// The variable `wname` with the low `bits` of `rhs` in it: the rest of the register stays.
fn merged(ctx: &FnCtx<'_>, wname: &str, bits: u8, mut rhs: String) -> String {
    let (mask_val, mask) = if bits == 8 { (0xffu64, "0xff") } else { (0xffffu64, "0xffff") };
    if crate::carry_alu::is_pointer(ctx, &rhs) {
        rhs = crate::carry_alu::as_address(crate::brackets::trim_parens(&rhs));
    }
    let rp = crate::simplify::grouped(crate::c_types::stored(&rhs, usize::from(bits)));
    let low = rhs.parse::<u64>().map_or_else(|_| format!("({rp} & {mask})"), |n| format!("{}", n & mask_val));
    if low == "0" { format!("({wname} & ~{mask})") } else { format!("(({wname} & ~{mask}) | {low})") }
}

pub fn assign(
    ctx: &FnCtx<'_>,
    state: &mut State,
    instruction: &Instruction,
    ins_idx: usize,
    mut rhs: String,
    lines: &mut Vec<String>,
) -> Option<String> {
    if ctx.ssa.fpu.as_ref().is_some_and(|stack| stack.makes_word(instruction.ip())) {
        return None;
    }
    if instruction.op0_kind() == OpKind::Register {
        if instruction.op0_register().size() == 4
            && let Some(v) = rhs
                .strip_prefix("0x")
                .and_then(|h| u64::from_str_radix(h, 16).ok())
                .or_else(|| rhs.parse::<i64>().ok().map(i64::cast_unsigned))
        {
            rhs = crate::expr::num(v & 0xffff_ffff);
        }
        let full = instruction.op0_register().full_register();
        state.rodata_ptrs.remove(&full);
        state.inline_regs.remove(&full);
        if gpr_idx(full).is_none() {
            state.set_reg(full, rhs);
            return None;
        }
        let meta = &ctx.ssa.metas[ins_idx];
        if meta.elide_def {
            return None;
        }
        let wid = meta.def_web?;
        let web = &ctx.ssa.webs[wid];
        // Only a web one instruction defines, with no value from the caller and no bytes kept, holds
        // the same value at every read.
        if web.defs.len() == 1 && web.is_param.is_none() && web.init_from_arg.is_none() && meta.partial_merge.is_none()
        {
            if matches!(rhs.as_str(), "-1" | "0xffffffffffffffff" | "0") {
                state.const_saved.insert(wid, rhs.clone());
            }
            if import_arity(&rhs).is_some() || rhs.starts_with("fn_") {
                state.fn_saved.insert(wid, rhs.clone());
            }
        }
        if let Some(bits) = meta.partial_merge {
            if crate::widths::is_high(instruction.op0_register()) {
                lines.push(format!("{} = {};", web.name, with_high(instruction, &web.name, &rhs)));
                state.regs.insert(full, web.name.clone());
                return Some(web.name.clone());
            }
            let wname = &web.name;
            let merged = merged(ctx, wname, bits, rhs);
            lines.push(format!("{wname} = {merged};"));
            state.regs.insert(full, wname.clone());
            return Some(wname.clone());
        }
        if crate::widths::is_high(instruction.op0_register()) {
            // The rest of the register has no value.
            rhs = with_high(instruction, "0", &rhs);
        }
        if meta.can_inline
            && !ctx.is_marked(instruction)
            && (instruction.mnemonic() == Mnemonic::Lea || rhs.len() <= 56)
        {
            let text = held(ctx, instruction, web.max_read_bytes > 4, rhs);
            state.inline_regs.insert(full, text);
            return None;
        }
        if web.total_reads == 0 && !ctx.partial_slice && !ctx.is_marked(instruction) {
            return None;
        }
        let wname = web.name.clone();
        let declared = ctx.types.declared_bits(&wname).unwrap_or(64);
        let cuts = declared <= 32;
        if usize::from(declared) <= instruction.op0_register().size() * 8 {
            crate::c_types::stored(&rhs.clone(), usize::from(declared)).clone_into(&mut rhs);
        }
        let written = u8::try_from(instruction.op0_register().size() * 8).unwrap_or(64);
        if written < 32 && declared > written {
            // `dec cl` of a variable that has more than a byte.
            rhs = held(ctx, instruction, false, rhs);
        } else if written == 32 && cuts {
            // The variable cuts the value itself.
            crate::c_types::stored(&rhs.clone(), 32).clone_into(&mut rhs);
        } else if written == 32
            && (ctx.types.is_wide(&rhs, 32) || ctx.types.is_negative(&rhs) || ctx.types.is_call(&rhs))
        {
            rhs = crate::c_types::fit(&rhs, 32);
        }
        if wname != rhs {
            lines.push(format!("{wname} = {rhs};"));
        }
        state.regs.insert(full, wname.clone());
        return Some(wname);
    }
    let size = i64::try_from(instruction.memory_size().size()).unwrap_or(0);
    if let Some((start, inside)) = crate::stack_numbers::place(&ctx.ssa.stack, instruction) {
        let stored = inside..inside + size;
        crate::wide_slots::keep_old(ctx, state, instruction, (&stack_name(start), stored), lines);
    }
    if !ctx.ssa.stack.numbers.is_empty()
        && let Some(line) = crate::stack_numbers::store(ctx, instruction, ins_idx, &rhs)
    {
        lines.extend(line);
        return None;
    }
    store(ctx, state, instruction, rhs, lines)
}

/// The assignment of `rhs` to the memory that `instruction` names.
fn store(
    ctx: &FnCtx<'_>,
    state: &mut State,
    instruction: &Instruction,
    mut rhs: String,
    lines: &mut Vec<String>,
) -> Option<String> {
    let bits = instruction.memory_size().size() * 8;
    // A slot that is declared longer does not cut the value.
    let slot = ctx.ssa.stack.norm_by_ip.get(&instruction.ip()).map(|&norm| stack_name(norm));
    let longer = slot.and_then(|name| ctx.types.declared_bits(&name)).is_some_and(|slot| usize::from(slot) > bits);
    if !longer {
        crate::c_types::stored(&rhs.clone(), bits).clone_into(&mut rhs);
    }
    crate::outgoing::store(ctx, state, instruction, &rhs);
    if let Some(&norm) = ctx.ssa.stack.norm_by_ip.get(&instruction.ip())
        && !instruction.is_ip_rel_memory_operand()
    {
        if ctx.ssa.stack.spill_to_arg.contains_key(&norm) {
            return None;
        }
        let size = i64::try_from(instruction.memory_size().size()).unwrap_or(0);
        let whole = size == 16;
        for at in [norm, norm + 8].into_iter().take(if whole { 2 } else { 1 }) {
            // The last places of a `long double` have room for more than it.
            let stored = 0..(size + 3) & !3;
            crate::wide_slots::keep_old(ctx, state, instruction, (&stack_name(at), stored), lines);
        }
        let number = whole && crate::wide_slots::is_number(&rhs, instruction);
        if whole && !number && ctx.ssa.stack.split.contains(&norm) {
            lines.extend(crate::wide_slots::store(&ctx.types, norm, &rhs));
            return None;
        }
        let sname = stack_name(norm);
        // A slot that also holds integers takes the bits of a number.
        let ty = if state.singles.contains(&rhs) { "f32" } else { "f64" };
        let bits = crate::float_alu::memory_number(instruction)
            .or_else(|| number.then_some(ty))
            .filter(|_| ctx.types.declared_type(&sname).is_some_and(|ty| !ty.starts_with('f')));
        if bits == Some(crate::fpu::F80) {
            lines.push(format!("*(f80 *)&{sname} = {rhs};"));
            return Some(sname);
        }
        let rhs = bits.map_or_else(|| rhs.clone(), |ty| format!("{ty}_bits({})", crate::brackets::trim_parens(&rhs)));
        lines.push(format!("{sname} = {rhs};"));
        return Some(sname);
    }
    let lhs = match state.cur_arg.filter(|_| instruction.memory_index() == Register::None) {
        Some(place) => {
            let ty = crate::expr::mem_type(instruction.memory_size());
            crate::stack_args::stored(instruction, &state.stack_arg(place), place, ty)
        }
        None => crate::carry_alu::subscript(ctx, mem_expr(ctx.image, ctx.locations, state, instruction)),
    };
    let lhs = moves::sse_store_lhs(instruction, lhs);
    if let Some(both) = crate::wide_slots::store_pair(&lhs, &rhs, &crate::expr::num) {
        lines.extend(both);
        return None;
    }
    lines.push(format!("{lhs} = {rhs};"));
    None
}
