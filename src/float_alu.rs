/*
 * XRef — x86-64 binary analysis and cross-reference tooling
 * Copyright (c) 2026 Alexander Panasenko
 *
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

use crate::{
    c_step::{FnCtx, assign},
    cond::Flags,
    expr::{State, reg_name},
    image::Image,
    sig::xmm::{F32, F64, read_width},
    ssa_webs::SsaCfg,
};
use std::collections::{HashMap, HashSet};

use iced_x86::{ConditionCode, Instruction, Mnemonic, OpKind, Register};

/// The C condition a branch on `ucomisd` flags takes. An unordered compare (a NaN) sets ZF, PF and
/// CF: `ja` and `jae` are then false, as C's `>` and `>=` are, so they need no NaN test; `jb`, `jbe`
/// and `je` are true, and `jne` false where C's `!=` is true, so those keep one.
pub fn condition(cc: ConditionCode, flags: &Flags) -> String {
    let unordered = format!("(isnan({}) || isnan({}))", flags.lhs, flags.rhs);
    match cc {
        ConditionCode::e | ConditionCode::le => format!("({} == {} || {})", flags.lhs, flags.rhs, unordered),
        ConditionCode::ne | ConditionCode::g => format!("({} != {} && !{})", flags.lhs, flags.rhs, unordered),
        ConditionCode::b => format!("({} < {} || {})", flags.lhs, flags.rhs, unordered),
        ConditionCode::ae => format!("({} >= {})", flags.lhs, flags.rhs),
        ConditionCode::be => format!("({} <= {} || {})", flags.lhs, flags.rhs, unordered),
        ConditionCode::a => format!("({} > {})", flags.lhs, flags.rhs),
        ConditionCode::p => unordered,
        ConditionCode::np => format!("!{unordered}"),
        ConditionCode::o | ConditionCode::s | ConditionCode::l => "0".to_owned(),
        ConditionCode::no | ConditionCode::ns | ConditionCode::ge => "1".to_owned(),
        ConditionCode::None => format!("cc_float_{cc:?}({}, {})", flags.lhs, flags.rhs),
    }
}

/// The legacy SSE mnemonic of a VEX scalar form (`vaddsd` → `addsd`); others unchanged.
pub const fn legacy(mnemonic: Mnemonic) -> Mnemonic {
    match mnemonic {
        Mnemonic::Vaddsd => Mnemonic::Addsd,
        Mnemonic::Vsubsd => Mnemonic::Subsd,
        Mnemonic::Vmulsd => Mnemonic::Mulsd,
        Mnemonic::Vdivsd => Mnemonic::Divsd,
        Mnemonic::Vsqrtsd => Mnemonic::Sqrtsd,
        Mnemonic::Vmaxsd => Mnemonic::Maxsd,
        Mnemonic::Vminsd => Mnemonic::Minsd,
        Mnemonic::Vmovapd => Mnemonic::Movapd,
        Mnemonic::Vucomisd => Mnemonic::Ucomisd,
        Mnemonic::Vcomisd => Mnemonic::Comisd,
        Mnemonic::Vucomiss => Mnemonic::Ucomiss,
        Mnemonic::Vcomiss => Mnemonic::Comiss,
        Mnemonic::Vmovsd => Mnemonic::Movsd,
        Mnemonic::Vmovss => Mnemonic::Movss,
        Mnemonic::Vcvtsi2sd => Mnemonic::Cvtsi2sd,
        Mnemonic::Vcvttsd2si => Mnemonic::Cvttsd2si,
        Mnemonic::Vcvtsd2si => Mnemonic::Cvtsd2si,
        Mnemonic::Vcvtss2sd => Mnemonic::Cvtss2sd,
        Mnemonic::Vaddss => Mnemonic::Addss,
        Mnemonic::Vsubss => Mnemonic::Subss,
        Mnemonic::Vmulss => Mnemonic::Mulss,
        Mnemonic::Vdivss => Mnemonic::Divss,
        Mnemonic::Vsqrtss => Mnemonic::Sqrtss,
        Mnemonic::Vmaxss => Mnemonic::Maxss,
        Mnemonic::Vminss => Mnemonic::Minss,
        Mnemonic::Vcvtsi2ss => Mnemonic::Cvtsi2ss,
        Mnemonic::Vcvttss2si => Mnemonic::Cvttss2si,
        Mnemonic::Vcvtss2si => Mnemonic::Cvtss2si,
        Mnemonic::Vcvtsd2ss => Mnemonic::Cvtsd2ss,
        Mnemonic::Vmovaps => Mnemonic::Movaps,
        Mnemonic::Vmovups => Mnemonic::Movups,
        Mnemonic::Vmovddup => Mnemonic::Movddup,
        Mnemonic::Vmovdqa => Mnemonic::Movdqa,
        Mnemonic::Vmovdqu => Mnemonic::Movdqu,
        Mnemonic::Vmovupd => Mnemonic::Movupd,
        Mnemonic::Vroundsd => Mnemonic::Roundsd,
        Mnemonic::Vroundss => Mnemonic::Roundss,
        other => other,
    }
}

/// Operand indices of the left and right scalar sources: `op dst, src` reads `dst` and `src`; the
/// VEX form `op dst, left, right[, imm]` writes `dst` from `left` and `right` (for moves,
/// conversions, square roots and rounding `left` only supplies the upper lanes).
pub fn sources(ins: &Instruction) -> (u32, u32) {
    if ins.op_count() >= 3 && legacy(ins.mnemonic()) != ins.mnemonic() { (1, 2) } else { (0, 1) }
}

/// Scalar operations reading both sources as values; the others read only the right one.
const fn binary(mnemonic: Mnemonic) -> bool {
    matches!(
        mnemonic,
        Mnemonic::Addsd
            | Mnemonic::Subsd
            | Mnemonic::Mulsd
            | Mnemonic::Divsd
            | Mnemonic::Maxsd
            | Mnemonic::Minsd
            | Mnemonic::Addss
            | Mnemonic::Subss
            | Mnemonic::Mulss
            | Mnemonic::Divss
            | Mnemonic::Maxss
            | Mnemonic::Minss
            | Mnemonic::Ucomisd
            | Mnemonic::Comisd
            | Mnemonic::Ucomiss
            | Mnemonic::Comiss
    )
}

/// The operand a read-only constant may be loaded from: the right source, or `c` of an FMA.
fn constant_source(ins: &Instruction) -> u32 {
    if fused::fma(ins.mnemonic()).is_some() { 2 } else { sources(ins).1 }
}

/// The type an instruction lifted here writes: scalar SSE, a VEX `vmovss` merge, or an FMA.
fn lifted_type(ins: &Instruction) -> Option<&'static str> {
    if ins.mnemonic() == Mnemonic::Vmovss && ins.op_count() == 3 {
        return Some(F32);
    }
    scalar_float(ins.mnemonic()).or_else(|| fused::fma(ins.mnemonic()).map(|fma| fma.ty))
}

/// Scalar SSE instructions lifted here, with the type of the value they produce.
const fn scalar_float(mnemonic: Mnemonic) -> Option<&'static str> {
    match legacy(mnemonic) {
        Mnemonic::Addsd
        | Mnemonic::Subsd
        | Mnemonic::Mulsd
        | Mnemonic::Divsd
        | Mnemonic::Sqrtsd
        | Mnemonic::Maxsd
        | Mnemonic::Minsd
        | Mnemonic::Movapd
        | Mnemonic::Ucomisd
        | Mnemonic::Comisd
        | Mnemonic::Movsd
        | Mnemonic::Movddup
        | Mnemonic::Cvtsi2sd
        | Mnemonic::Cvttsd2si
        | Mnemonic::Cvtsd2si
        | Mnemonic::Roundsd
        | Mnemonic::Cvtss2sd => Some(F64),
        Mnemonic::Addss
        | Mnemonic::Subss
        | Mnemonic::Mulss
        | Mnemonic::Divss
        | Mnemonic::Sqrtss
        | Mnemonic::Maxss
        | Mnemonic::Minss
        | Mnemonic::Cvtsi2ss
        | Mnemonic::Cvttss2si
        | Mnemonic::Cvtss2si
        | Mnemonic::Roundss
        | Mnemonic::Ucomiss
        | Mnemonic::Comiss
        | Mnemonic::Vbroadcastss
        | Mnemonic::Cvtsd2ss => Some(F32),
        _ => None,
    }
}

/// A 128-bit `xmm` operand; `ymm`/`zmm` vector work is not scalar float.
pub fn is_xmm_register(register: Register) -> bool {
    register.is_xmm()
}

/// The `len` bytes at `address` when they are constant data: in a read-only segment, or in a
/// read-only code segment outside every function (Delphi keeps its constants in `.text`).
pub fn read_only_bytes(image: &Image, address: u64, len: usize) -> Option<&[u8]> {
    let end = address.checked_add(u64::try_from(len).ok()?)?;
    let in_readonly = image.metadata.load_segments.iter().any(|segment| {
        !segment.writable
            && address >= segment.va
            && segment.va.checked_add(segment.file_size).is_some_and(|file_end| end <= file_end)
            && (!segment.executable || !in_function(image, address, end))
    });
    in_readonly.then(|| image.read(address, len)).flatten()
}

/// Whether `address..end` (a constant of at most 16 bytes) touches a known function: by binary
/// search, since this runs for every float load a whole-binary dump lifts.
fn in_function(image: &Image, address: u64, end: u64) -> bool {
    image.function_at(address).is_some() || image.function_at(end.saturating_sub(1)).is_some()
}

fn read_only_data(image: &Image, address: u64) -> Option<u64> {
    let bytes = read_only_bytes(image, address, 8)?;
    Some(u64::from_le_bytes(bytes.try_into().ok()?))
}

/// `NAN` has one pattern of bits. Another one can be an integer that the code moves like a number.
pub fn double_literal(bits: u64) -> String {
    const NAN: u64 = 0x7ff8 << 48;
    match f64::from_bits(bits) {
        value if value.is_nan() && bits != NAN => format!("f64_from_bits({bits:#x})"),
        value if value.is_nan() => "NAN".to_owned(),
        f64::INFINITY => "INFINITY".to_owned(),
        f64::NEG_INFINITY => "-INFINITY".to_owned(),
        value => format!("{value:?}"),
    }
}

pub fn float_literal(bits: u32) -> String {
    const NAN: u32 = 0x7fc0 << 16;
    match f32::from_bits(bits) {
        value if value.is_nan() && bits != NAN => format!("f32_from_bits({bits:#x})"),
        value if value.is_nan() => "NAN".to_owned(),
        f32::INFINITY => "INFINITY".to_owned(),
        f32::NEG_INFINITY => "-INFINITY".to_owned(),
        value => format!("{value:?}f"),
    }
}

fn expression(mnemonic: Mnemonic, left: &str, right: &str, source_bits: u32, dest_bits: u32) -> Option<String> {
    Some(match mnemonic {
        // `movddup` and `vbroadcastss` also copy the number to the other lanes.
        Mnemonic::Movsd | Mnemonic::Movss | Mnemonic::Movapd | Mnemonic::Movddup | Mnemonic::Vbroadcastss => {
            right.to_owned()
        }
        Mnemonic::Addsd | Mnemonic::Addss => format!("({left} + {right})"),
        Mnemonic::Subsd | Mnemonic::Subss => format!("({left} - {right})"),
        Mnemonic::Mulsd | Mnemonic::Mulss => format!("({left} * {right})"),
        Mnemonic::Divsd | Mnemonic::Divss => format!("({left} / {right})"),
        Mnemonic::Sqrtsd => format!("sqrt({right})"),
        Mnemonic::Sqrtss => format!("sqrtf({right})"),
        // Intel MAXSD/MINSD return the source operand for equal values and unordered inputs.
        Mnemonic::Maxsd | Mnemonic::Maxss => format!("({left} > {right} ? {left} : {right})"),
        Mnemonic::Minsd | Mnemonic::Minss => format!("({left} < {right} ? {left} : {right})"),
        Mnemonic::Cvtsi2sd => format!("(f64)(i{source_bits})({right})"),
        Mnemonic::Cvtsi2ss => format!("(f32)(i{source_bits})({right})"),
        Mnemonic::Cvtss2sd => format!("(f64)({right})"),
        Mnemonic::Cvtsd2ss => format!("(f32)({right})"),
        Mnemonic::Cvttsd2si | Mnemonic::Cvttss2si => {
            format!("(i{dest_bits})({right}) /* truncates toward zero; NaN/out-of-range yields i{dest_bits}_min */")
        }
        // `cvtsd2si` rounds as MXCSR says: to the nearest, ties to even, unless the program changed it.
        Mnemonic::Cvtsd2si | Mnemonic::Cvtss2si => {
            format!(
                "(i{dest_bits})lrint({right}) /* rounds to nearest even; NaN/out-of-range yields i{dest_bits}_min */"
            )
        }
        _ => return None,
    })
}

/// Whether the xmm register that `ins_idx` writes is read as a float, and with what width: by the next
/// instructions in the order of the code, up to one that writes it.
fn float_use(ssa: &SsaCfg, ins_idx: usize) -> Option<&'static str> {
    let index = crate::sig::xmm::xmm_index(ssa.insns[ins_idx].op0_register())?;
    let mut factory = iced_x86::InstructionInfoFactory::new();
    for ins in &ssa.insns[ins_idx + 1..] {
        let (reads, writes) = crate::sig::xmm::xmm_rw(&mut factory, ins);
        if reads & (1 << index) != 0 {
            if matches!(legacy(ins.mnemonic()), Mnemonic::Movss) && ins.op0_kind() == OpKind::Memory {
                return Some(F32);
            }
            let lifted = lifted_type(ins).filter(|_| !ins.is_string_instruction());
            return lifted.and_then(|_| read_width(ins.mnemonic()).or(lifted));
        }
        let ends = matches!(ins.flow_control(), iced_x86::FlowControl::Call | iced_x86::FlowControl::IndirectCall);
        if writes & (1 << index) != 0 || ends {
            return None;
        }
    }
    None
}

fn write_float(
    ctx: &FnCtx<'_>,
    state: &mut State,
    ins: &Instruction,
    block: &mut crate::cfg::Block,
    expression: &str,
    ty: &str,
) {
    // The line can go into another expression, where the type of the variable is lost.
    let longer = ty == F32 && !is_single(expression, &|name| bits::is_single(ctx, state, name));
    let expression = &if longer { format!("(f32)({expression})") } else { expression.to_owned() };
    if ty == F32 {
        state.singles.insert(format!("fp_{:x}", ins.ip()));
    }
    let register = ins.op0_register().full_register();
    let name = format!("fp_{:x}", ins.ip());
    block.stmts.push(format!("{ty} {name} = {expression};"));
    state.inline_regs.remove(&register);
    state.rodata_ptrs.remove(&register);
    state.set_reg(register, name);
    let _ = state.reg(register);
}

/// Width of a floating-point memory source that may be a read-only constant.
fn constant_width(mnemonic: Mnemonic) -> Option<&'static str> {
    if let Some(fma) = fused::fma(mnemonic) {
        return Some(fma.ty);
    }
    match legacy(mnemonic) {
        Mnemonic::Cvtsi2sd | Mnemonic::Cvtsi2ss | Mnemonic::Movapd => None,
        Mnemonic::Movss | Mnemonic::Ucomiss | Mnemonic::Comiss | Mnemonic::Roundss => Some(F32),
        Mnemonic::Roundsd => Some(F64),
        m => scalar_float(m).and_then(|_| read_width(m)),
    }
}

fn operand(image: &Image, ins: &Instruction, index: u32, operand: String, address: Option<u64>) -> String {
    match constant_width(ins.mnemonic()).filter(|_| index == constant_source(ins)) {
        Some(width) => lift_operand_as(image, ins, index, operand, width, address),
        None => operand,
    }
}

/// The operand in memory as a number of the type `width`: a constant, or a load with that type.
fn lift_operand_as(
    image: &Image,
    ins: &Instruction,
    index: u32,
    operand: String,
    width: &'static str,
    known: Option<u64>,
) -> String {
    if ins.op_kind(index) != OpKind::Memory {
        return operand;
    }
    let address = if ins.is_ip_rel_memory_operand() {
        Some(ins.ip_rel_memory_address())
    } else if ins.memory_base() == Register::None && ins.memory_index() == Register::None {
        Some(ins.memory_displacement64())
    } else {
        address::in_text(&operand).or(known)
    };
    // A load that is not a constant reads a float from memory: `*(f32 *)`, `*(f64 *)`.
    let typed = |ty: &str| {
        let mut loads = ["*(", "(("].into_iter();
        let found = loads.find_map(|open| Some((open, operand.strip_prefix(&format!("{open}u64 *)"))?)));
        found.map_or_else(|| operand.clone(), |(open, rest)| format!("{open}{ty} *){rest}"))
    };
    if width == F32 {
        let constant = address.and_then(|va| read_only_bytes(image, va, 4)).and_then(|b| b.try_into().ok());
        return constant.map_or_else(|| typed(F32), |bytes| float_literal(u32::from_le_bytes(bytes)));
    }
    address.and_then(|va| read_only_data(image, va)).map_or_else(|| typed(F64), double_literal)
}

/// The type of the number in floating point that `ins` reads or writes in memory.
pub fn memory_number(ins: &Instruction) -> Option<&'static str> {
    match ins.memory_size() {
        iced_x86::MemorySize::Float64 => Some(F64),
        iced_x86::MemorySize::Float32 => Some(F32),
        iced_x86::MemorySize::Float80 => Some(crate::fpu::F80),
        _ => None,
    }
}

/// `text` as a number of the type `ty`: a stack slot that also has other values keeps the bits.
pub fn from_bits(ctx: &FnCtx<'_>, text: String, ty: &str) -> String {
    // A `long double` there has the value of the number, no bits.
    let integer = ctx.types.declared_type(&text).is_some_and(|declared| !declared.starts_with('f'));
    if integer && text.starts_with("slot_") { format!("{ty}_from_bits({text})") } else { text }
}

/// The functions that give a double.
const DOUBLES: [&str; 14] = [
    "fabs(",
    "sqrt(",
    "copysign(",
    "f64_from_bits(",
    "fma(",
    "floor(",
    "ceil(",
    "trunc(",
    "round(",
    "roundeven(",
    "nearbyint(",
    "rint(",
    "fmin(",
    "fmax(",
];

/// Whether C computes `text` as a `float`: a choice and a number with another sign have the type of their
/// parts, and `single` says it of a variable.
pub fn is_single(text: &str, single: &dyn Fn(&str) -> bool) -> bool {
    let text = crate::brackets::trim_parens(text);
    if let Some((_, one, other)) = crate::brackets::choice(text) {
        return is_single(one, single) && is_single(other, single);
    }
    if let Some(positive) = text.strip_prefix('-') {
        return is_single(positive, single);
    }
    if text.starts_with(|first: char| first.is_ascii_digit()) && text.contains('.') {
        return text.ends_with('f');
    }
    // `fabs(x)` and `f64_from_bits(v)` are doubles, `fabsf(x)` is not.
    if DOUBLES.iter().any(|start| text.starts_with(start)) || text.starts_with("(f64)") || text.starts_with("*(f64 *)")
    {
        return false;
    }
    let name = text.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'_');
    !name || text.starts_with(|first: char| first.is_ascii_digit()) || single(text)
}

/// The operand `text` in memory as the number that `ins` reads there: a stack slot that also holds integers has
/// its bits.
pub fn slot_number(ctx: &FnCtx<'_>, ins: &Instruction, text: String) -> String {
    let Some(ty) = memory_number(ins) else { return text };
    let integer = ctx.types.declared_type(&text).is_some_and(|declared| !declared.starts_with('f'));
    match (integer, ty) {
        (false, _) => text,
        // No integer in C has 80 bits.
        (true, crate::fpu::F80) => format!("*({ty} *)&{text}"),
        (true, _) => format!("{ty}_from_bits({text})"),
    }
}

/// Whether the lifter keeps the comparison `mnemonic` makes as the flags.
pub const fn sets_flags(mnemonic: Mnemonic) -> bool {
    matches!(legacy(mnemonic), Mnemonic::Ucomisd | Mnemonic::Comisd | Mnemonic::Ucomiss | Mnemonic::Comiss)
        || crate::fpu::lift::sets_flags(mnemonic)
}

pub fn lift_operand(image: &Image, ins: &Instruction, index: u32, expression: String, address: Option<u64>) -> String {
    operand(image, ins, index, expression, address)
}

pub fn step(
    ctx: &FnCtx<'_>,
    state: &mut State,
    ins: &Instruction,
    ins_idx: usize,
    block: &mut crate::cfg::Block,
) -> bool {
    let mnemonic = legacy(ins.mnemonic());
    if mask::step(ctx, state, ins, ins_idx, block)
        || select::step(ctx, state, ins, ins_idx, block)
        || crate::fpu::lift::step(ctx, state, ins, ins_idx, block)
        || bits::step(ctx, state, ins, ins_idx, block)
    {
        return true;
    }
    // `vmovss dst, merge, src` takes the scalar from `src`; the two-operand `movss` forms are moves.
    let Some(ty) = lifted_type(ins).filter(|_| !ins.is_string_instruction()) else { return false };
    if (0..ins.op_count()).any(|i| ins.op_kind(i) == OpKind::Register && ins.op_register(i).size() > 16) {
        // `vmovapd ymm0, ymm1`, packed AVX work: not a scalar.
        return false;
    }
    if mnemonic == Mnemonic::Movapd && (ins.op0_kind() != OpKind::Register || ins.op1_kind() != OpKind::Register) {
        return false;
    }
    if let Some(fma) = fused::fma(ins.mnemonic()) {
        let [a, b, c] = fma.order.map(|index| ctx.op(state, ins, index));
        write_float(ctx, state, ins, block, &fma.expression([&a, &b, &c]), ty);
        return true;
    }
    let (left_index, right_index) = sources(ins);
    // A merge operand only supplies upper lanes: reading it would mark a register used.
    let left = if binary(mnemonic) { ctx.op(state, ins, left_index) } else { String::new() };
    let right = ctx.op(state, ins, right_index);
    let [left, right] = [(left, left_index), (right, right_index)].map(|(text, index)| {
        let register = ins.op_kind(index) == OpKind::Register && ins.op_register(index).is_xmm();
        let ty = read_width(ins.mnemonic()).filter(|_| register);
        if let Some(ty) = ty { from_bits(ctx, text, ty) } else { text }
    });
    let [left, right] = if matches!(mnemonic, Mnemonic::Addss | Mnemonic::Subss | Mnemonic::Mulss | Mnemonic::Divss) {
        // C computes with a `float` in a variable of the other type as with a double.
        let single = |name: &str| bits::is_single(ctx, state, name);
        [left, right].map(|text| if is_single(&text, &single) { text } else { format!("(f32)({text})") })
    } else {
        [left, right]
    };
    // `pxor xmm1, xmm1; divss xmm1, xmm1` is 0.0 / 0.0, and C divides 0 by 0 as integers.
    let [left, right] = if left == "0" && right == "0" {
        let zero = if read_width(ins.mnemonic()) == Some(F32) { "0.0f" } else { "0.0" };
        [zero, zero].map(str::to_owned)
    } else {
        [left, right]
    };
    if matches!(mnemonic, Mnemonic::Ucomisd | Mnemonic::Comisd | Mnemonic::Ucomiss | Mnemonic::Comiss) {
        state.flags = Some(Flags::float_cmp(left, right));
        return true;
    }
    if matches!(mnemonic, Mnemonic::Roundsd | Mnemonic::Roundss) {
        let rounded = fused::rounding(ins, mnemonic == Mnemonic::Roundss, &right);
        write_float(ctx, state, ins, block, &rounded, ty);
        return true;
    }
    let source_bits = u32::try_from(if ins.op_kind(right_index) == OpKind::Memory {
        ins.memory_size().size() * 8
    } else {
        ins.op_register(right_index).size() * 8
    })
    .unwrap_or(64);
    let dest_bits = u32::try_from(if ins.op0_kind() == OpKind::Register { ins.op0_register().size() * 8 } else { 64 })
        .unwrap_or(64);
    let Some(expression) = expression(mnemonic, &left, &right, source_bits, dest_bits) else { return false };
    if mnemonic == Mnemonic::Movsd && ins.op0_kind() != OpKind::Register {
        return false;
    }
    if ins.op0_kind() == OpKind::Register && is_xmm_register(ins.op0_register()) {
        write_float(ctx, state, ins, block, &expression, ty);
    } else {
        let _ = assign(ctx, state, ins, ins_idx, expression, &mut block.stmts);
    }
    true
}

pub fn rip_memory_address(ins: &Instruction) -> Option<u64> {
    if ins.op1_kind() != OpKind::Memory {
        return None;
    }
    if ins.is_ip_rel_memory_operand() {
        Some(ins.ip_rel_memory_address())
    } else if ins.memory_base() == Register::None && ins.memory_index() == Register::None {
        Some(ins.memory_displacement64())
    } else {
        None
    }
}

pub mod address;
mod bits;
pub mod fused;
pub mod guards;
mod lanes;
mod mask;
mod select;
pub mod truth;
mod u64_idiom;
pub use bits::name_bits;
pub use mask::{is_mask, is_masked, joins, loads, masked_type};
pub use u64_idiom::step_u64_conversion_idiom;

/// Adds `f64 zmmN;` (`f32` when every lifted use is single precision) for xmm registers used by
/// lifted scalar instructions and named in `lines`, except float parameter registers (`homes`) and names already in `decls`.
/// `header` is the line with the parameters.
pub fn merge_declarations(
    ssa: &SsaCfg,
    homes: &[(Register, String)],
    (header, lines): (&str, &[String]),
    decls: &mut Vec<String>,
) {
    let used: HashSet<String> = lines.iter().flat_map(|line| crate::c::line_idents(line)).collect();
    let mut registers: std::collections::BTreeMap<String, bool> = std::collections::BTreeMap::new();
    for ins in &ssa.insns {
        // A load of a `float` is a move.
        let loads = (ins.mnemonic() == Mnemonic::Movss).then_some(F32);
        let result = lifted_type(ins).or(loads).filter(|_| !ins.is_string_instruction());
        let Some(result) = result else { continue };
        let fma = fused::fma(ins.mnemonic()).is_some();
        // The upper-lane merge operand of a single-source VEX form holds no scalar value.
        let merge = (!fma && !binary(legacy(ins.mnemonic())) && sources(ins) == (1, 2)).then_some(1);
        for operand in 0..ins.op_count() {
            let register = ins.op_register(operand);
            if ins.op_kind(operand) != OpKind::Register
                || Some(operand) == merge
                || !is_xmm_register(register)
                || homes.iter().any(|(home, _)| *home == register.full_register())
            {
                continue;
            }
            let width = if operand == 0 || fma { result } else { read_width(ins.mnemonic()).unwrap_or(F64) };
            *registers.entry(reg_name(register)).or_insert(true) &= width == F32;
        }
    }
    // `movaps xmm2, xmm0` in front of a branch: both have the same type.
    loop {
        let known = |register: Register| {
            let home = homes.iter().any(|(home, _)| *home == register.full_register());
            home.then_some(false).or_else(|| registers.get(&reg_name(register)).copied())
        };
        let copied = ssa.insns.iter().filter(|ins| crate::sig::xmm::is_reg_copy(ins)).find_map(|ins| {
            let (to, from) = (ins.op0_register(), ins.op1_register());
            let missing = is_xmm_register(to) && known(to).is_none() && used.contains(&reg_name(to));
            if missing { Some((reg_name(to), known(from)?)) } else { None }
        });
        let Some((name, single)) = copied else { break };
        registers.insert(name, single);
    }
    // What gets nothing but numbers is one: `zmm2 = (-arg_f0);`.
    let mut others: HashMap<&str, bool> = HashMap::new();
    // 0 is a number when a call takes it: `xorps xmm1, xmm1` in front of `mix(x, zmm1)`.
    let mut passed: HashSet<String> = HashSet::new();
    for line in lines.iter().filter(|line| crate::float_inline::has_call(line)) {
        let whole = |name: &str| {
            let rest = line.replace(&format!("low32({name})"), "").replace(&format!("low64({name})"), "");
            crate::idents::has_ident(&rest, name)
        };
        passed.extend(crate::c::line_idents(line).into_iter().filter(|name| whole(name)));
    }
    for line in lines {
        let Some((name, value)) = line.trim().strip_suffix(';').and_then(|line| line.split_once(" = ")) else {
            continue;
        };
        if name.strip_prefix("zmm").is_some_and(|digits| digits.bytes().all(|byte| byte.is_ascii_digit())) {
            let slot = |ty: &str| decls.iter().any(|line| line.trim_start().starts_with(&format!("{ty} {value};")));
            let zero = value == "0" && passed.contains(name);
            *others.entry(name).or_insert(true) &= zero || is_number(value) || slot(F64) || slot(F32);
        }
    }
    for (name, _) in others.into_iter().filter(|&(_, number)| number) {
        registers.entry(name.to_owned()).or_insert(true);
    }
    // What gets nothing but values of 16 bytes has that type.
    let wide = |value: &str| ["*(u128 *)", "((u128)", "wide_"].iter().any(|start| value.starts_with(start));
    let mut wides: HashMap<&str, bool> = HashMap::new();
    for line in lines {
        let parts = line.trim().strip_suffix(';').and_then(|line| line.split_once(" = "));
        let Some((name, value)) = parts.filter(|(name, _)| name.starts_with("zmm")) else { continue };
        *wides.entry(name).or_insert(true) &= wide(value);
    }
    let wides = wides.into_iter().filter(|&(name, wide)| wide && name.len() <= 5 && !registers.contains_key(name));
    let mut wides: Vec<String> = wides.map(|(name, _)| format!("  u128 {name};")).collect();
    wides.sort_unstable();
    decls.extend(wides);
    keep_doubles(&mut registers, header, lines, decls);
    // A value that the listing folds or carries under another name needs no variable.
    for (name, single) in registers.into_iter().filter(|(name, _)| used.contains(name)) {
        let declared = decls
            .iter()
            .any(|line| line.split_whitespace().nth(1).is_some_and(|declared| declared.trim_end_matches(';') == name));
        if !declared {
            decls.push(format!("  {} {name};", if single { F32 } else { F64 }));
        }
    }
}

/// Whether the text of a value shows that it is a number in floating point.
fn is_number(value: &str) -> bool {
    let value = crate::brackets::bare(value);
    let value = value.strip_prefix('-').unwrap_or(value);
    let starts = ["fp_", "arg_f", "fabs", "sqrt", "copysign", "(f64)", "(f32)", "f64_from_bits(", "f32_from_bits("];
    starts.iter().any(|start| value.starts_with(start))
        || value.trim_end_matches('f').parse::<f64>().is_ok() && value.contains('.')
}

/// A variable that also gets a double, as in `movaps xmm6, xmm3`, cannot be a `f32`.
fn keep_doubles(
    registers: &mut std::collections::BTreeMap<String, bool>,
    header: &str,
    lines: &[String],
    decls: &[String],
) {
    let texts = || lines.iter().chain(decls).map(String::as_str).chain([header]);
    let word = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'_';
    let singles: HashSet<&str> = texts()
        .flat_map(|line| line.match_indices("f32 ").map(move |(at, _)| &line[at + 4..]))
        .map(|rest| &rest[..rest.bytes().take_while(|&byte| word(byte)).count()])
        .collect();
    loop {
        let single = |name: &str| registers.get(name).copied().unwrap_or_else(|| singles.contains(name));
        let double = lines.iter().find_map(|line| {
            let (name, value) = line.trim().strip_suffix(';')?.split_once(" = ")?;
            (registers.get(name) == Some(&true) && !is_single(value, &single)).then(|| name.to_owned())
        });
        let Some(name) = double else { return };
        registers.insert(name, false);
    }
}

#[cfg(test)]
mod tests;
