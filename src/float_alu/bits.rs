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
//! `movq` of a double to and from memory are scalar moves. 8 bytes that only pass through an xmm register
//! stay a `u64` (#526).

use std::collections::HashSet;

use iced_x86::{FlowControl, Instruction, InstructionInfoFactory, Mnemonic, OpAccess, OpKind, Register};

use super::{F32, F64, float_use, is_xmm_register, write_float};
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
fn is_float(ctx: &FnCtx<'_>, state: &State, text: &str) -> bool {
    if let Some((_, one, other)) = crate::brackets::choice(crate::brackets::trim_parens(text)) {
        return [one, other].into_iter().all(|arm| is_float(ctx, state, arm));
    }
    text.starts_with("fp_")
        || text.starts_with("*(f64 *)")
        || text.starts_with("((f64 *)")
        || ctx.types.declared_type(text) == Some(F64)
        || text.parse::<f64>().is_ok_and(|_| text.contains('.'))
        || state.homes.iter().any(|(reg, name)| name == text && reg.is_zmm() && name.starts_with("arg_f"))
}

pub(super) fn is_single(ctx: &FnCtx<'_>, state: &State, text: &str) -> bool {
    state.singles.contains(text)
        || text.starts_with("*(f32 *)")
        || text.ends_with('f') && text.parse::<f64>().is_err() && text.trim_end_matches('f').parse::<f64>().is_ok()
        || ctx.types.declared_type(text) == Some(F32)
        || (text.starts_with("arg_f") && ctx.singles.iter().any(|name| name == text))
}

/// What becomes of the 8 bytes that an instruction puts into an xmm register.
enum Loaded {
    Double,
    /// They go on to memory or to a general register as they are. `there` says that the one instruction
    /// that takes them can read them itself.
    Bits {
        there: bool,
    },
}

fn is_eight_byte_move(ins: &Instruction, index: u8) -> bool {
    use Mnemonic as M;
    let from = ins.op_count() == 2 && crate::sig::xmm::reg_operand(ins, 1) == Some(index);
    let general = ins.op0_kind() == OpKind::Register && ins.op0_register().is_gpr64();
    let to_memory = matches!(ins.mnemonic(), M::Movq | M::Vmovq | M::Movlps | M::Movlpd | M::Vmovlps | M::Vmovlpd);
    from && (ins.op0_kind() == OpKind::Memory && to_memory || general && matches!(ins.mnemonic(), M::Movq | M::Vmovq))
}

/// The type of the number that `movq xmm0, rax` passes to the next call in the block.
fn passed(ctx: &FnCtx<'_>, ins_idx: usize) -> Option<&'static str> {
    let set = &ctx.ssa.insns[ins_idx];
    let index = crate::sig::xmm::xmm_index(set.op0_register())?;
    let of_size = if set.op1_register().size() == 8 { F64 } else { F32 };
    let mut factory = InstructionInfoFactory::new();
    let block = ctx.ssa.metas[ins_idx].block;
    let behind = ctx.ssa.insns.iter().zip(&ctx.ssa.metas).skip(ins_idx + 1).take_while(|(_, meta)| meta.block == block);
    for (ins, _) in behind {
        if let Some(floats) = ctx.ssa.call_floats.get(&ins.ip()) {
            if floats.args & (1 << index) == 0 {
                return None;
            }
            let target = crate::graph::call_target(ctx.image, ins);
            let params = target.map(|target| crate::sig::callee_float_abi(ctx.image, target).0).unwrap_or_default();
            let known = params.iter().find(|param| param.index == index).map(|param| param.ty);
            return known.or(Some(of_size));
        }
        let (read, written) = crate::sig::xmm::xmm_rw(&mut factory, ins);
        if read & (1 << index) != 0 {
            // `andps` takes the sign, and `cmpss` compares.
            return takes_number(ins.mnemonic()).then_some(of_size);
        }
        if written & (1 << index) != 0 {
            return None;
        }
    }
    None
}

/// Whether the instruction works with the numbers in its registers bit by bit, or compares them into a mask.
const fn takes_number(mnemonic: Mnemonic) -> bool {
    use Mnemonic as M;
    matches!(mnemonic, M::Andps | M::Andpd | M::Andnps | M::Andnpd | M::Xorps | M::Xorpd | M::Orps | M::Orpd)
        || matches!(mnemonic, M::Vandps | M::Vandpd | M::Vandnps | M::Vandnpd | M::Vxorps | M::Vxorpd)
        || matches!(mnemonic, M::Vorps | M::Vorpd | M::Cmpss | M::Cmpsd | M::Vcmpss | M::Vcmpsd)
        || matches!(mnemonic, M::Blendvps | M::Blendvpd | M::Vblendvps | M::Vblendvpd)
}

/// What an instruction does to the number in an `xmm` register.
enum Sets {
    Type(Option<&'static str>),
    Copy(Register),
    Nothing,
}

/// What the instruction `at` does to `register`. GCC knows which calls leave it alone.
fn sets(ctx: &FnCtx<'_>, at: usize, register: Register) -> Sets {
    let ins = &ctx.ssa.insns[at];
    let result = ctx.ssa.call_floats.get(&ins.ip()).and_then(|floats| floats.result);
    if result.is_some() && register == Register::ZMM0 {
        return Sets::Type(result);
    }
    if ins.op0_kind() != OpKind::Register || ins.op0_register().full_register() != register {
        return Sets::Nothing;
    }
    if crate::sig::xmm::is_reg_copy(ins) {
        return Sets::Copy(ins.op1_register().full_register());
    }
    Sets::Type(super::masked_type(ctx.image, &ctx.ssa.insns, at).or_else(|| super::lifted_type(ins)))
}

/// The instructions that can run right before the one at `at`; none when a jump table leads to it.
fn before(ctx: &FnCtx<'_>, at: usize) -> Vec<usize> {
    let insns = &ctx.ssa.insns;
    let falls = |&last: &usize| {
        let flow = insns[last].flow_control();
        !matches!(flow, FlowControl::UnconditionalBranch | FlowControl::IndirectBranch | FlowControl::Return)
    };
    let last = at.checked_sub(1);
    if last.is_some_and(|last| ctx.ssa.metas[last].block == ctx.ssa.metas[at].block) {
        return last.into_iter().collect();
    }
    let ip = insns[at].ip();
    let jumps = (0..insns.len()).filter(|&from| crate::scan::branch_target(&insns[from]) == Some(ip));
    jumps.chain(last.filter(falls)).collect()
}

/// The type of the number that the code in front of `ins_idx` has put into `register`: that of the last
/// instruction or call that sets it on every way to it.
fn last_type(ctx: &FnCtx<'_>, ins_idx: usize, register: Register) -> Option<&'static str> {
    /// How many instructions to look at.
    const FAR: usize = 4000;
    let register = register.full_register();
    let (mut open, mut seen) = (vec![(ins_idx, register)], HashSet::new());
    let mut found = None;
    while let Some((at, held)) = open.pop() {
        if !seen.insert((at, held)) {
            continue;
        }
        let last = before(ctx, at);
        if last.is_empty() || seen.len() > FAR {
            return last_above(ctx, ins_idx, register);
        }
        for at in last {
            match sets(ctx, at, held) {
                Sets::Nothing => open.push((at, held)),
                Sets::Copy(source) => open.push((at, source)),
                Sets::Type(ty) if ty.is_some() && found.is_none_or(|known| Some(known) == ty) => found = ty,
                Sets::Type(_) => return None,
            }
        }
    }
    found
}

/// The same of the last instruction above, for code that a jump table leads to.
fn last_above(ctx: &FnCtx<'_>, ins_idx: usize, mut register: Register) -> Option<&'static str> {
    for at in (0..ins_idx).rev() {
        match sets(ctx, at, register) {
            Sets::Nothing => {}
            Sets::Copy(source) => register = source,
            Sets::Type(ty) => return ty,
        }
    }
    None
}

/// Follows the register that `ins_idx` sets to the end of its block, a write or a call.
fn loaded(ctx: &FnCtx<'_>, ins_idx: usize) -> Option<Loaded> {
    if float_use(ctx.ssa, ins_idx) == Some(F64) {
        return Some(Loaded::Double);
    }
    let first = &ctx.ssa.insns[ins_idx];
    let index = crate::sig::xmm::xmm_index(first.op0_register())?;
    let mut factory = InstructionInfoFactory::new();
    // The registers that the address is made of.
    let base: Vec<_> = [first.memory_base(), first.memory_index()].map(iced_x86::Register::full_register).into();
    let (mut takers, mut there) = (0, first.op1_kind() == OpKind::Memory);
    let block = ctx.ssa.metas[ins_idx].block;
    for (at, ins) in ctx.ssa.insns.iter().enumerate().skip(ins_idx + 1) {
        if ctx.ssa.metas[at].block != block {
            // Code behind the block can compute with it: a double serves the moves, too.
            let reads = |(other, meta): (&Instruction, &crate::ssa_webs::InsnMeta)| {
                meta.block != block && crate::sig::xmm::xmm_rw(&mut factory, other).0 & (1 << index) != 0
            };
            if ctx.ssa.insns.iter().zip(&ctx.ssa.metas).any(reads) {
                return (takers > 0).then_some(Loaded::Double);
            }
            break;
        }
        // A call, or a jump to another function, that takes the register as an argument.
        if ctx.ssa.call_floats.get(&ins.ip()).is_some_and(|floats| floats.args & (1 << index) != 0) {
            let target = crate::graph::call_target(ctx.image, ins);
            let params = target.map(|target| crate::sig::callee_float_abi(ctx.image, target).0).unwrap_or_default();
            let single = params.iter().any(|param| param.index == index && param.ty == F32);
            return (!single).then_some(Loaded::Double);
        }
        if matches!(ins.flow_control(), FlowControl::Call | FlowControl::IndirectCall) {
            break;
        }
        let (read, written) = crate::sig::xmm::xmm_rw(&mut factory, ins);
        if read & (1 << index) != 0 {
            if !is_eight_byte_move(ins, index) {
                return None;
            }
            takers += 1;
        }
        if takers == 0 {
            let used = factory.info(ins).used_registers();
            let moves = used.iter().any(|used| {
                !matches!(used.access(), OpAccess::Read | OpAccess::CondRead)
                    && base.contains(&used.register().full_register())
            });
            let stores =
                factory.info(ins).used_memory().iter().any(|memory| {
                    !matches!(memory.access(), OpAccess::Read | OpAccess::CondRead | OpAccess::NoMemAccess)
                });
            there &= !moves && !stores;
        }
        if written & (1 << index) != 0 {
            break;
        }
    }
    (takers > 0).then_some(Loaded::Bits { there: there && takers == 1 })
}

/// Keeps the 8 bytes `value` that `ins` puts into an xmm register.
fn hold_bits(state: &mut State, ins: &Instruction, value: String, there: bool, block: &mut Block) {
    let register = ins.op0_register().full_register();
    let text = if there && is_bits(&value) {
        value
    } else {
        let name = format!("bits_{:x}", ins.ip());
        block.stmts.push(format!("u64 {name} = {value};"));
        name
    };
    state.inline_regs.remove(&register);
    state.rodata_ptrs.remove(&register);
    state.set_reg(register, text);
}

/// Whether `text` is 8 bytes that [`hold_bits`] has kept.
fn is_bits(text: &str) -> bool {
    text.starts_with("bits_") || text.starts_with("*(u64 *)") || text.starts_with("((u64 *)")
}

/// Whether all that reads the register that `ins_idx` sets tests or keeps its lowest bit.
fn reads_one_bit(ctx: &FnCtx<'_>, ins_idx: usize) -> bool {
    let Some(web) = ctx.ssa.metas[ins_idx].def_web else { return false };
    let register = ctx.ssa.insns[ins_idx].op0_register().full_register();
    let mut readers =
        ctx.ssa.insns.iter().zip(&ctx.ssa.metas).filter(|(_, meta)| meta.web_of_read(register) == Some(web));
    ctx.ssa.webs[web].defs.len() == 1
        && readers.all(|(ins, _)| {
            matches!(ins.mnemonic(), Mnemonic::And | Mnemonic::Test)
                && ins.op0_register().full_register() == register
                && ins.op0_kind() == OpKind::Register
                && ins.try_immediate(1).is_ok_and(|bits| bits == 1)
        })
}

/// The bits of an `xmm` register that `movq rax, xmm0` or `movd eax, xmm0` moves to a general one.
fn bits_out(ctx: &FnCtx<'_>, state: &mut State, ins: &Instruction, ins_idx: usize) -> String {
    let value = state.reg(ins.op1_register());
    let whole = ins.op0_register().size() == 8;
    if let Some((condition, _)) = super::select::condition(&value).filter(|_| !whole) {
        // All bits of a mask are the same, and `test al, 1` needs one.
        return if reads_one_bit(ctx, ins_idx) { format!("({condition})") } else { format!("-(u32)({condition})") };
    }
    // `movd eax, xmm1` takes a number of 32 bits, whatever its variable is declared as.
    let short = !whole && last_type(ctx, ins_idx, ins.op1_register()) == Some(F32);
    let single = short || is_single(ctx, state, &value);
    let bits = inside(&value, "f64_from_bits").or_else(|| inside(&value, "f32_from_bits"));
    match bits {
        Some(bits) => bits.to_owned(),
        None if value == "0" => value,
        None if whole && is_bits(&value) => value,
        // A vector, or what nothing shows to be a number, has bits and no type.
        None if !single && !is_float(ctx, state, &value) => {
            format!("{}({value})", if whole { "low64" } else { "low32" })
        }
        None if whole => format!("f64_bits({value})"),
        None if single => format!("f32_bits({value})"),
        None => format!("(u32)f64_bits({value})"),
    }
}

/// `low64(zmm2)` of a register that turns out to hold a number is `f64_bits(zmm2)`: `declared` tells its type.
pub fn name_bits(lines: &mut [String], declared: &dyn Fn(&str) -> Option<&'static str>) {
    for line in lines {
        for (vague, exact) in [("low64(", ("f64", "f64_bits(")), ("low32(", ("f32", "f32_bits("))] {
            let mut from = 0;
            while let Some(at) = line.get(from..).and_then(|rest| rest.find(vague)).map(|at| from + at) {
                from = at + vague.len();
                let name = line[from..].split(')').next().unwrap_or_default();
                if declared(name) == Some(exact.0) {
                    line.replace_range(at..from, exact.1);
                }
            }
        }
    }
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
        let text = bits_out(ctx, state, ins, ins_idx);
        let _ = assign(ctx, state, ins, ins_idx, text, &mut block.stmts);
        return true;
    }
    if double
        && is_xmm(0)
        && is_gpr(1)
        && ins.op1_register().size() == 8
        && matches!(loaded(ctx, ins_idx), Some(Loaded::Bits { .. }))
    {
        let value = ctx.op(state, ins, 1);
        hold_bits(state, ins, value, false, block);
        return true;
    }
    if is_xmm(0) && is_gpr(1) {
        let Some(ty) = float_use(ctx.ssa, ins_idx).or_else(|| passed(ctx, ins_idx)) else { return false };
        let value = ctx.op(state, ins, 1);
        // `cvtsi2sd` and the integer vector code read other bits.
        let wide = ins.op1_register().size() == 8;
        if (ty == F64) != wide {
            return false;
        }
        let name = if ty == F64 { "f64_from_bits" } else { "f32_from_bits" };
        let text = inside(&value, if ty == F64 { "f64_bits" } else { "f32_bits" })
            .map_or_else(|| format!("{name}({value})"), str::to_owned);
        write_float(ctx, state, ins, block, &text, ty);
        return true;
    }
    let as_float =
        |text: String| text.strip_prefix("*(u64 *)").map_or_else(|| text.clone(), |rest| format!("*(f64 *){rest}"));
    if !double && !low {
        return false;
    }
    if is_xmm(0) && ins.op1_kind() == OpKind::Memory {
        let to = if double { loaded(ctx, ins_idx) } else { None };
        let to = to.or_else(|| (float_use(ctx.ssa, ins_idx) == Some(F64)).then_some(Loaded::Double));
        let value = match to {
            Some(Loaded::Double) => as_float(ctx.op(state, ins, 1)),
            Some(Loaded::Bits { there }) => {
                let value = ctx.op(state, ins, 1);
                hold_bits(state, ins, value, there, block);
                return true;
            }
            None => return false,
        };
        write_float(ctx, state, ins, block, &value, F64);
        return true;
    }
    if ins.op0_kind() == OpKind::Memory && is_xmm(1) {
        let value = state.reg(ins.op1_register());
        if is_bits(&value) {
            let _ = assign(ctx, state, ins, ins_idx, value, &mut block.stmts);
            return true;
        }
        if !is_float(ctx, state, &value) || is_single(ctx, state, &value) {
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
