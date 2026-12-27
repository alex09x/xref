/*
 * XRef — the assignment of a temporary that reaches a line of pseudo-C (#282)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! `movq rax, xmm0` and `movq xmm0, rax` move the bits of a double, `movd` those of a float: the value
//! is `f64_bits(x)` or `f64_from_bits(v)`, as a cast would convert the number (#490), and `low64(x)` for
//! what is not known to be a number. `movlps` and the
//! `movq` of a double to and from memory are scalar moves.

use iced_x86::{Instruction, Mnemonic, OpKind};

use super::{F64, float_use, is_xmm_register, write_float};
use crate::c_step::{FnCtx, assign};
use crate::cfg::Block;
use crate::expr::State;

/// The text inside `name(...)` when that is all of `text`.
fn inside<'t>(text: &'t str, name: &str) -> Option<&'t str> {
    let inner = text.strip_prefix(name)?.strip_prefix('(')?.strip_suffix(')')?;
    let mut depth = 0;
    let closes = |c: char| {
        depth += i32::from(c == '(') - i32::from(c == ')');
        depth < 0
    };
    (!inner.chars().any(closes)).then_some(inner)
}

/// Whether `text` is a value that pseudo-C holds as a float: a named one, a parameter or a constant.
fn is_float(state: &State, text: &str) -> bool {
    text.starts_with("fp_")
        || text.parse::<f64>().is_ok_and(|_| text.contains('.'))
        || state.homes.iter().any(|(reg, name)| name == text && reg.is_zmm() && name.starts_with("arg_f"))
}

fn is_single(ctx: &FnCtx<'_>, state: &State, text: &str) -> bool {
    state.singles.contains(text) || (text.starts_with("arg_f") && ctx.singles.iter().any(|name| name == text))
}

pub(super) fn step(ctx: &FnCtx<'_>, state: &mut State, ins: &Instruction, ins_idx: usize, block: &mut Block) -> bool {
    let mnemonic = ins.mnemonic();
    let is_xmm = |index: u32| ins.op_kind(index) == OpKind::Register && is_xmm_register(ins.op_register(index));
    let is_gpr = |index: u32| ins.op_kind(index) == OpKind::Register && ins.op_register(index).is_gpr();
    let double = matches!(mnemonic, Mnemonic::Movq | Mnemonic::Vmovq);
    let low = matches!(mnemonic, Mnemonic::Movlps | Mnemonic::Movlpd | Mnemonic::Vmovlps | Mnemonic::Vmovlpd);
    if !double
        && !low
        && !matches!(mnemonic, Mnemonic::Movd | Mnemonic::Vmovd | Mnemonic::Movmskpd | Mnemonic::Movmskps)
    {
        return false;
    }
    if ins.op_count() != 2 {
        return false;
    }
    if matches!(mnemonic, Mnemonic::Movmskpd | Mnemonic::Movmskps) {
        // The sign of each lane, as the compiler's builtin of this name gives it.
        let value = state.reg(ins.op1_register());
        let name = if mnemonic == Mnemonic::Movmskpd { "movmskpd" } else { "movmskps" };
        let _ = assign(ctx, state, ins, ins_idx, format!("{name}({value})"), &mut block.stmts);
        return true;
    }
    if is_gpr(0) && is_xmm(1) {
        let value = state.reg(ins.op1_register());
        let whole = ins.op0_register().size() == 8;
        let single = is_single(ctx, state, &value);
        let bits = inside(&value, "f64_from_bits").or_else(|| inside(&value, "f32_from_bits"));
        let text = match bits {
            Some(bits) => bits.to_owned(),
            None if value == "0" => value,
            None if whole && value.starts_with("*(u64 *)") => value,
            // A vector, or what nothing shows to be a number, has bits and no type.
            None if !single && !is_float(state, &value) => {
                format!("{}({value})", if whole { "low64" } else { "low32" })
            }
            None if whole => format!("f64_bits({value})"),
            None if single => format!("f32_bits({value})"),
            None => format!("(u32)f64_bits({value})"),
        };
        let _ = assign(ctx, state, ins, ins_idx, text, &mut block.stmts);
        return true;
    }
    if is_xmm(0) && is_gpr(1) {
        let Some(ty) = float_use(ctx.ssa, ins_idx) else { return false };
        let value = ctx.op(state, ins, 1);
        // `cvtsi2sd` and the integer vector code read other bits.
        let wide = ins.op1_register().size() == 8;
        if (ty == F64) != wide {
            return false;
        }
        let name = if ty == F64 { "f64_from_bits" } else { "f32_from_bits" };
        let text = inside(&value, if ty == F64 { "f64_bits" } else { "f32_bits" })
            .map_or_else(|| format!("{name}({value})"), str::to_owned);
        write_float(state, ins, block, &text, ty);
        return true;
    }
    let as_float =
        |text: String| text.strip_prefix("*(u64 *)").map_or_else(|| text.clone(), |rest| format!("*(f64 *){rest}"));
    if !double && !low {
        return false;
    }
    if is_xmm(0) && ins.op1_kind() == OpKind::Memory {
        if float_use(ctx.ssa, ins_idx) != Some(F64) {
            return false;
        }
        let value = as_float(ctx.op(state, ins, 1));
        write_float(state, ins, block, &value, F64);
        return true;
    }
    if ins.op0_kind() == OpKind::Memory && is_xmm(1) {
        let value = state.reg(ins.op1_register());
        if !is_float(state, &value) || is_single(ctx, state, &value) {
            return false;
        }
        let from = block.stmts.len();
        let _ = assign(ctx, state, ins, ins_idx, value, &mut block.stmts);
        if let Some(line) = block.stmts.get_mut(from) {
            *line = as_float(std::mem::take(line));
        }
        return true;
    }
    false
}
