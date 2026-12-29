/*
 * XRef — a choice between two numbers by a mask
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! `x < y ? a : b` without a branch: `cmpltsd` sets all bits of a register or none, `andpd` keeps `a` where
//! they are set, `andnpd` keeps `b` where they are not, and `orpd` joins the two (#567). With AVX `vblendvpd`
//! does the last three. The parts stay expressions until they are one choice.

use iced_x86::{Instruction, Mnemonic, OpKind, Register};

use super::{F32, F64, double_literal, float_literal, is_xmm_register, read_only_bytes, write_float};
use crate::brackets::{choice, trim_parens};
use crate::c_step::FnCtx;
use crate::cfg::Block;
use crate::expr::State;
use crate::image::Image;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Compare,
    And,
    /// The second operand where the bits of the first are not set.
    AndNot,
    Or,
    Blend,
}

/// Whether the comparison of two vectors at `insns[at]` serves only its first lane: the result goes to a
/// general register (`a < b && b < c`) or into a choice between two numbers.
fn is_scalar(insns: &[Instruction], at: usize) -> bool {
    use Mnemonic as M;
    let Some(mut register) = crate::sig::xmm::xmm_index(insns[at].op0_register()) else { return false };
    let mut factory = iced_x86::InstructionInfoFactory::new();
    for ins in insns[at + 1..].iter().take(24) {
        let (reads, writes) = crate::sig::xmm::xmm_rw(&mut factory, ins);
        if reads & (1 << register) != 0 {
            let to = (ins.op0_kind() == OpKind::Register).then(|| ins.op0_register());
            match ins.mnemonic() {
                M::Movd | M::Vmovd | M::Movq | M::Vmovq => return to.is_some_and(Register::is_gpr),
                M::Andpd
                | M::Andps
                | M::Andnpd
                | M::Andnps
                | M::Orpd
                | M::Orps
                | M::Pand
                | M::Pandn
                | M::Por
                | M::Vandpd
                | M::Vandps
                | M::Vandnpd
                | M::Vandnps
                | M::Vorpd
                | M::Vorps
                | M::Vpand
                | M::Vpandn
                | M::Vpor => {
                    let Some(next) = to.and_then(crate::sig::xmm::xmm_index) else { return false };
                    register = next;
                }
                _ => return super::lifted_type(ins).is_some_and(|_| super::legacy(ins.mnemonic()) != M::Movapd),
            }
        } else if writes & (1 << register) != 0 {
            return false;
        }
    }
    false
}

/// What `insns[at]` does with masks, and the type that its mnemonic names. Compilers write `andps` for doubles too.
fn kind(insns: &[Instruction], at: usize) -> Option<(Kind, &'static str)> {
    use Mnemonic as M;
    let ins = &insns[at];
    if ins.is_string_instruction() || ins.op0_kind() != OpKind::Register || !is_xmm_register(ins.op0_register()) {
        return None;
    }
    Some(match ins.mnemonic() {
        M::Cmpsd | M::Vcmpsd => (Kind::Compare, F64),
        M::Cmpss | M::Vcmpss => (Kind::Compare, F32),
        M::Cmppd | M::Vcmppd if is_scalar(insns, at) => (Kind::Compare, F64),
        M::Cmpps | M::Vcmpps if is_scalar(insns, at) => (Kind::Compare, F32),
        M::Andpd | M::Vandpd | M::Pand | M::Vpand => (Kind::And, F64),
        M::Andps | M::Vandps => (Kind::And, F32),
        M::Andnpd | M::Vandnpd | M::Pandn | M::Vpandn => (Kind::AndNot, F64),
        M::Andnps | M::Vandnps => (Kind::AndNot, F32),
        M::Orpd | M::Vorpd | M::Por | M::Vpor => (Kind::Or, F64),
        M::Orps | M::Vorps => (Kind::Or, F32),
        M::Blendvpd | M::Vblendvpd => (Kind::Blend, F64),
        M::Blendvps | M::Vblendvps => (Kind::Blend, F32),
        _ => return None,
    })
}

const fn bits_type(ty: &str) -> &'static str {
    if ty.len() == 3 && ty.as_bytes()[1] == b'6' { "u64" } else { "u32" }
}

/// The number that has all bits set when `condition` holds, and none when it does not.
fn mask(condition: &str, ty: &str) -> String {
    format!("{ty}_from_bits(-({})({condition}))", bits_type(ty))
}

/// The condition of a [`mask`], and its type.
pub(super) fn condition(text: &str) -> Option<(&str, &'static str)> {
    [F64, F32].into_iter().find_map(|ty| {
        let inner = text.strip_prefix(&format!("{ty}_from_bits(-({})(", bits_type(ty)))?.strip_suffix("))")?;
        Some((inner, ty))
    })
}

const fn zero(ty: &str) -> &'static str {
    if ty.as_bytes()[1] == b'6' { "0.0" } else { "0.0f" }
}

const fn sign_bit(ty: &str) -> &'static str {
    if ty.as_bytes()[1] == b'6' { "0x8000000000000000" } else { "0x80000000" }
}

/// A number with the sign of `value` and no other bits.
pub(super) fn sign(value: &str, ty: &str) -> String {
    format!("{ty}_from_bits({ty}_bits({}) & {})", trim_parens(value), sign_bit(ty))
}

/// The number whose [`sign`] `text` is, and its type.
fn signed(text: &str) -> Option<(&str, &'static str)> {
    [F64, F32].into_iter().find_map(|ty| {
        let inner = text.strip_prefix(&format!("{ty}_from_bits({ty}_bits("))?;
        Some((inner.strip_suffix(&format!(") & {})", sign_bit(ty)))?, ty))
    })
}

/// `size` with the sign of `value`: only a number that is not below 0 takes the sign as it is.
fn with_sign(size: &str, value: &str, ty: &str, block: &Block) -> Option<String> {
    let double = ty == F64;
    let positive = size.trim_end_matches('f').parse::<f64>().is_ok_and(f64::is_sign_positive)
        || block.stmts.iter().any(|line| line.starts_with(&format!("{ty} {size} = fabs")));
    positive.then(|| format!("{}({size}, {value})", if double { "copysign" } else { "copysignf" }))
}

/// What predicate `code` of `cmpsd` says of `a` and `b`. The negated ones hold for a NaN. AVX has 32 of them:
/// the upper 16 differ from the lower ones only in the NaNs that raise an exception.
fn compared(code: u8, a: &str, b: &str) -> Option<String> {
    let unordered = if a == b { format!("isnan({a})") } else { format!("(isnan({a}) || isnan({b}))") };
    Some(match code & 15 {
        _ if code > 31 => return None,
        0 => format!("{a} == {b}"),
        1 => format!("{a} < {b}"),
        2 => format!("{a} <= {b}"),
        3 => unordered,
        4 => format!("{a} != {b}"),
        5 => format!("!({a} < {b})"),
        6 => format!("!({a} <= {b})"),
        7 => format!("!{unordered}"),
        8 => format!("({a} == {b} || {unordered})"),
        9 => format!("!({a} >= {b})"),
        10 => format!("!({a} > {b})"),
        11 => "0".to_owned(),
        12 => format!("({a} < {b} || {a} > {b})"),
        13 => format!("{a} >= {b}"),
        14 => format!("{a} > {b}"),
        _ => "1".to_owned(),
    })
}

/// The type of a part of a choice: the 0 in it has one.
fn part(text: &str) -> Option<&'static str> {
    let (_, one, other) = choice(trim_parens(text))?;
    [F64, F32].into_iter().find(|ty| one == zero(ty) || other == zero(ty))
}

/// The operand `index` as a number: a register, or a constant in read-only data.
fn operand(ctx: &FnCtx<'_>, state: &mut State, ins: &Instruction, index: u32, ty: &str) -> Option<String> {
    if ins.op_kind(index) == OpKind::Register {
        let text = state.reg(ins.op_register(index).full_register());
        // `xorpd x, x`
        return Some(if text == "0" { zero(ty).to_owned() } else { super::from_bits(ctx, text, ty) });
    }
    if ins.op_kind(index) != OpKind::Memory {
        return None;
    }
    let Some(address) = super::address::known(ctx, state, ins) else {
        // A number that is on the stack with all of its register.
        let text = ctx.op(state, ins, index);
        return (ctx.types.declared_type(&text) == Some(ty)).then_some(text);
    };
    if ty == F64 {
        let bytes = read_only_bytes(ctx.image, address, 8)?.try_into().ok()?;
        return Some(double_literal(u64::from_le_bytes(bytes)));
    }
    let bytes = read_only_bytes(ctx.image, address, 4)?.try_into().ok()?;
    Some(float_literal(u32::from_le_bytes(bytes)))
}

/// `(c ? a : 0.0)` and `(c ? 0.0 : b)` in one: `(c ? a : b)`.
fn joined(one: &str, other: &str, ty: &str) -> Option<String> {
    let (a, b) = (choice(trim_parens(one))?, choice(trim_parens(other))?);
    if a.0 != b.0 {
        return None;
    }
    let none = zero(ty);
    match ((a.1, a.2), (b.1, b.2)) {
        ((_, second), (first, _)) if second == none && first == none => Some(format!("({} ? {} : {})", a.0, a.1, b.2)),
        ((first, _), (_, second)) if first == none && second == none => Some(format!("({} ? {} : {})", a.0, b.1, a.2)),
        _ => None,
    }
}

/// The register `register` holds the expression `text`, without a statement.
pub(super) fn hold(state: &mut State, register: Register, text: String) {
    let register = register.full_register();
    state.inline_regs.remove(&register);
    state.rodata_ptrs.remove(&register);
    state.set_reg(register, text);
    let _ = state.reg(register);
}

/// An operation with the bits of two numbers.
fn of_bits(a: &str, not: &str, operator: char, b: &str, ty: &str) -> String {
    let (a, b) = (trim_parens(a), trim_parens(b));
    format!("{ty}_from_bits({not}{ty}_bits({a}) {operator} {ty}_bits({b}))")
}

fn compare(ctx: &FnCtx<'_>, state: &mut State, ins: &Instruction, block: &mut Block, ty: &'static str) -> bool {
    let first = u32::from(ins.op_count() == 4);
    let Ok(code) = ins.try_immediate(ins.op_count() - 1) else { return false };
    let a = ctx.op(state, ins, first);
    let b = ctx.op(state, ins, first + 1);
    let b = super::lift_operand_as(ctx.image, ins, first + 1, b, ty, super::address::known(ctx, state, ins));
    let number = |text: String| if text == "0" { zero(ty).to_owned() } else { super::from_bits(ctx, text, ty) };
    if b.contains("u128") {
        return false;
    }
    let Some(mut text) = compared(u8::try_from(code).unwrap_or(u8::MAX), &number(a), &number(b)) else { return false };
    if text.contains('*') || crate::cond::has_call(&text) && !text.contains("isnan(") {
        // Memory can change before the choice reads it.
        let kept = format!("mask_{:x}", ins.ip());
        block.stmts.push(format!("u8 {kept} = {text};"));
        text = kept;
    }
    hold(state, ins.op0_register(), mask(&text, ty));
    true
}

/// `movapd xmm6, xmm4` of a mask or of a part of a choice: both registers have it.
fn copied(state: &mut State, ins: &Instruction) -> bool {
    let registers = ins.op_count() == 2 && (0..2).all(|index| ins.op_kind(index) == OpKind::Register);
    let moves = matches!(
        super::legacy(ins.mnemonic()),
        Mnemonic::Movapd | Mnemonic::Movaps | Mnemonic::Movupd | Mnemonic::Movups | Mnemonic::Movdqa | Mnemonic::Movdqu
    );
    if !registers || !moves || !is_xmm_register(ins.op0_register()) || !is_xmm_register(ins.op1_register()) {
        return false;
    }
    let text = state.reg(ins.op1_register().full_register());
    if condition(&text).is_none() && choice(trim_parens(&text)).is_none() {
        return false;
    }
    hold(state, ins.op0_register(), text);
    true
}

/// Lifts a comparison into a mask and the choice that masks make.
pub fn step(ctx: &FnCtx<'_>, state: &mut State, ins: &Instruction, ins_idx: usize, block: &mut Block) -> bool {
    if converted(ctx, state, ins, ins_idx, block) {
        return true;
    }
    if copied(state, ins) {
        return true;
    }
    let Some((kind, named)) = kind(&ctx.ssa.insns, ins_idx) else { return false };
    if kind == Kind::Compare {
        return compare(ctx, state, ins, block, named);
    }
    // The type is that of the comparison.
    let vex = ins.op_count() > 2;
    let (first, second) = if vex { (1, 2) } else { (0, 1) };
    let registers = [first, second].into_iter().filter(|&index| ins.op_kind(index) == OpKind::Register);
    let held: Vec<String> = registers.map(|index| state.reg(ins.op_register(index).full_register())).collect();
    let selector = match kind {
        Kind::Blend if ins.op_count() == 4 => state.reg(ins.op3_register().full_register()),
        Kind::Blend => state.reg(Register::ZMM0),
        _ => String::new(),
    };
    let types = |text: &String| condition(text).or_else(|| signed(text)).map(|(_, ty)| ty);
    let known = held.iter().chain([&selector]).find_map(types);
    let declared = |text: &String| ctx.types.declared_type(text).filter(|ty| matches!(*ty, F64 | F32));
    let known = known.or_else(|| held.iter().find_map(|text| part(text).or_else(|| declared(text))));
    let Some(ty) = known.or_else(|| chosen_type(ctx.image, &ctx.ssa.insns, ins_idx)) else { return false };
    let (Some(a), Some(b)) = (operand(ctx, state, ins, first, ty), operand(ctx, state, ins, second, ty)) else {
        return false;
    };
    let none = zero(ty);
    let of = |text: &str| condition(text).map(|(condition, _)| condition.to_owned());
    let text = match kind {
        Kind::And => match (of(&a), of(&b)) {
            (Some(a), Some(b)) => mask(&format!("({a}) && ({b})"), ty),
            (Some(condition), None) => format!("({condition} ? {b} : {none})"),
            (None, Some(condition)) => format!("({condition} ? {a} : {none})"),
            (None, None) => of_bits(&a, "", '&', &b, ty),
        },
        // Without a condition the mask comes from another block.
        Kind::AndNot => {
            of(&a).map_or_else(|| of_bits(&a, "~", '&', &b, ty), |condition| format!("({condition} ? {none} : {b})"))
        }
        Kind::Blend => match of(&selector) {
            Some(condition) => format!("({condition} ? {b} : {a})"),
            None => return false,
        },
        Kind::Or => match (of(&a), of(&b)) {
            (Some(a), Some(b)) => mask(&format!("({a}) || ({b})"), ty),
            _ => joined(&a, &b, ty)
                .or_else(|| with_sign(&a, signed(&b)?.0, ty, block))
                .or_else(|| with_sign(&b, signed(&a)?.0, ty, block))
                .unwrap_or_else(|| of_bits(&a, "", '|', &b, ty)),
        },
        Kind::Compare => return false,
    };
    let whole = matches!(kind, Kind::Or | Kind::Blend) || text.starts_with(&format!("{ty}_from_bits("));
    if whole && of(&text).is_none() {
        write_float(ctx, state, ins, block, &text, ty);
    } else {
        hold(state, ins.op0_register(), text);
    }
    true
}

/// `cvttpd2dq x, y; cvtdq2pd x, x` cuts a double to an `int` and makes it a double again, all in `xmm`.
fn converted(ctx: &FnCtx<'_>, state: &mut State, ins: &Instruction, ins_idx: usize, block: &mut Block) -> bool {
    use Mnemonic as M;
    let simd = |index: u32| ins.op_kind(index) == OpKind::Register && is_xmm_register(ins.op_register(index));
    if ins.op_count() != 2 || !simd(0) || !simd(1) {
        return false;
    }
    match ins.mnemonic() {
        _ if cuts(ins) => {}
        M::Cvtdq2pd | M::Vcvtdq2pd | M::Cvtdq2ps | M::Vcvtdq2ps => {
            let register = ins.op1_register().full_register();
            let source = state.reg(register);
            let ty = if matches!(ins.mnemonic(), M::Cvtdq2pd | M::Vcvtdq2pd) { F64 } else { F32 };
            let text = if source.starts_with("(i32)(") {
                format!("({ty}){source}")
            } else if last_write(&ctx.ssa.insns, ins_idx, register).is_some_and(|set| cuts(&ctx.ssa.insns[set])) {
                // Cut in another block: its variable holds the whole number.
                format!("({ty})({source})")
            } else {
                return false;
            };
            write_float(ctx, state, ins, block, &text, ty);
            return true;
        }
        _ => return false,
    }
    // Only where the number goes back.
    let Some(index) = crate::sig::xmm::xmm_index(ins.op0_register()) else { return false };
    let mut factory = iced_x86::InstructionInfoFactory::new();
    let reader = ctx.ssa.insns[ins_idx + 1..].iter().find_map(|next| {
        let (reads, writes) = crate::sig::xmm::xmm_rw(&mut factory, next);
        ((reads | writes) & (1 << index) != 0).then(|| (reads & (1 << index) != 0).then_some(next))
    });
    let back = [M::Cvtdq2pd, M::Vcvtdq2pd, M::Cvtdq2ps, M::Vcvtdq2ps];
    if !reader.flatten().is_some_and(|next| back.contains(&next.mnemonic())) {
        return false;
    }
    let source = state.reg(ins.op1_register().full_register());
    hold(state, ins.op0_register(), format!("(i32)({})", trim_parens(&source)));
    true
}

/// Whether `ins` cuts a number to an `int` in an `xmm` register.
fn cuts(ins: &Instruction) -> bool {
    use Mnemonic as M;
    matches!(ins.mnemonic(), M::Cvttpd2dq | M::Vcvttpd2dq | M::Cvttps2dq | M::Vcvttps2dq)
}

/// The type of the number that `insns[at]` leaves when it is a mask, or a part of the choice that one makes.
pub fn chosen_type(image: &Image, insns: &[Instruction], at: usize) -> Option<&'static str> {
    let ins = &insns[at];
    match ins.mnemonic() {
        Mnemonic::Cvtdq2pd | Mnemonic::Vcvtdq2pd | Mnemonic::Cvtdq2ps | Mnemonic::Vcvtdq2ps => {
            let source = ins.op1_register().full_register();
            let set = last_write(insns, at, source)?;
            let double = matches!(ins.mnemonic(), Mnemonic::Cvtdq2pd | Mnemonic::Vcvtdq2pd);
            return cuts(&insns[set]).then_some(if double { F64 } else { F32 });
        }
        _ => {}
    }
    if crate::sig::xmm::is_reg_copy(ins) {
        let set = last_write(insns, at, ins.op1_register().full_register())?;
        return chosen_type(image, insns, set);
    }
    let (kind, named) = kind(insns, at)?;
    if kind == Kind::Compare {
        return Some(named);
    }
    let sources = (0..ins.op_count()).filter(|&index| ins.op_kind(index) == OpKind::Register);
    let selector = (kind == Kind::Blend && ins.op_count() < 4).then_some(Register::ZMM0);
    sources.map(|index| ins.op_register(index).full_register()).chain(selector).find_map(|register| {
        let set = last_write(insns, at, register)?;
        if self::kind(insns, set).is_none() && !crate::sig::xmm::is_reg_copy(&insns[set]) {
            return None;
        }
        super::masked_type(image, insns, set)
    })
}

/// The last of the instructions right before `at` that writes `register`.
pub(super) fn last_write(insns: &[Instruction], at: usize, register: Register) -> Option<usize> {
    let from = at.saturating_sub(24);
    (from..at)
        .rev()
        .find(|&k| insns[k].op0_kind() == OpKind::Register && insns[k].op0_register().full_register() == register)
}

#[cfg(test)]
mod tests {
    use super::{F32, F64, compared, condition, joined, mask};

    #[test]
    fn a_mask_and_its_opposite_make_one_choice() {
        assert_eq!(condition(&mask("a < b", F64)), Some(("a < b", F64)));
        assert_eq!(condition(&mask("a < b", F32)), Some(("a < b", F32)));
        assert_eq!(condition("f64_from_bits(x)"), None);
        let (kept, left) = ("(a < b ? 1.5 : 0.0)", "(a < b ? 0.0 : b)");
        assert_eq!(joined(kept, left, F64).as_deref(), Some("(a < b ? 1.5 : b)"));
        assert_eq!(joined(left, kept, F64).as_deref(), Some("(a < b ? 1.5 : b)"));
        assert_eq!(joined(kept, "(a > b ? 0.0 : b)", F64), None);
        assert_eq!(joined(kept, kept, F64), None);
    }

    #[test]
    fn a_predicate_says_where_a_nan_goes() {
        let text = |code| compared(code, "a", "b").unwrap_or_default();
        assert_eq!((text(1), text(6)), ("a < b".to_owned(), "!(a <= b)".to_owned()));
        assert_eq!(text(7), "!(isnan(a) || isnan(b))");
        assert_eq!(compared(3, "a", "a").as_deref(), Some("isnan(a)"));
        assert_eq!((text(12), text(30)), ("(a < b || a > b)".to_owned(), "a > b".to_owned()));
        assert_eq!(compared(32, "a", "b"), None);
    }
}
