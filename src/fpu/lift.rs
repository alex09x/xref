/*
 * XRef — x87 floating-point instructions in pseudo-C (#283)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! `fld` pushes a value, arithmetic works on `st(0)` and another register or memory, the `p` forms pop, and
//! `fst` and `fstp` store. Each entry of the stack is a name or a constant here: every load and operation has a
//! variable of its own, `f80 fp_1000 = (fp_ff0 * 2.0);`, which [`crate::float_inline`] puts into the line that
//! reads it.

use iced_x86::{ConditionCode, Instruction, MemorySize, Mnemonic as M, OpKind, Register};

use super::rounding::Mode;
use super::status::{self, Status};
use super::{F80, is_x87, literal};
use crate::c_step::{FnCtx, assign};
use crate::cfg::Block;
use crate::cond::{Flags, cond_expr, neg_cond_expr};
use crate::expr::State;
use crate::float_alu::{double_literal, float_literal, read_only_bytes};
use crate::sig::xmm::{F32, F64};

/// `st(index)`, or its name when the stack entry was set before this block.
pub fn peek(state: &State, index: usize) -> String {
    let at = state.x87.len().checked_sub(index + 1);
    at.and_then(|at| state.x87.get(at).cloned()).unwrap_or_else(|| format!("st{index}"))
}

fn set(state: &mut State, index: usize, value: String) {
    if let Some(at) = state.x87.len().checked_sub(index + 1) {
        state.x87[at] = value;
    }
}

/// The stack index of an `ST(i)` register operand.
fn st_index(register: Register) -> Option<usize> {
    register.is_st().then(|| register as usize - Register::ST0 as usize)
}

/// The type that an x87 instruction reads or writes in memory.
pub const fn memory_type(size: MemorySize) -> Option<&'static str> {
    Some(match size {
        MemorySize::Float32 => F32,
        MemorySize::Float64 => F64,
        MemorySize::Float80 => F80,
        MemorySize::Int16 => "i16",
        MemorySize::Int32 => "i32",
        MemorySize::Int64 => "i64",
        _ => return None,
    })
}

/// `*(u64 *)(p)` as `*(ty *)(p)` and `((u64 *)p)[i]` as `((ty *)p)[i]`; another expression (a stack slot) as it
/// is.
pub fn typed(text: &str, ty: &str) -> String {
    let access = ["*(", "(("].into_iter().find_map(|open| {
        let (old, rest) = text.strip_prefix(open)?.split_once(" *)")?;
        old.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_').then(|| format!("{open}{ty} *){rest}"))
    });
    access.unwrap_or_else(|| text.to_owned())
}

/// Whether C computes with `text`, a name or a constant, as a `long double`.
fn is_long(text: &str) -> bool {
    text.starts_with(['f', 'x', 's']) || text.ends_with(['L', 'l'])
}

/// Whether `ins` reads its operand in memory and does not take the address.
fn only_reads(ins: &Instruction) -> bool {
    let compares = matches!(ins.mnemonic(), M::Cmp | M::Test | M::Push);
    let loads = is_x87(ins) && !matches!(ins.mnemonic(), M::Fst | M::Fstp | M::Fist | M::Fistp | M::Fisttp);
    ins.mnemonic() != M::Lea && (ins.op0_kind() != OpKind::Memory || compares || loads)
}

/// Whether the text of a load is an argument that the function never changes: the name has the value everywhere.
fn is_fixed(ctx: &FnCtx<'_>, state: &State, ins: &Instruction, text: &str) -> bool {
    let Some(place) = state.cur_arg.filter(|&place| state.stack_arg(place) == text) else { return false };
    let places = &ctx.ssa.stack.arg_by_ip;
    let same = |ins: &&Instruction| places.get(&ins.ip()).is_some_and(|other| other.index == place.index);
    memory_type(ins.memory_size()).is_some_and(|ty| ctx.types.declared_type(text) == Some(ty))
        && ctx.ssa.insns.iter().filter(same).all(only_reads)
}

/// A memory operand: a constant when the bytes are read-only data, else the load with the type of the operand,
/// and whether it is one that has to happen here.
fn memory(ctx: &FnCtx<'_>, state: &mut State, ins: &Instruction, index: u32) -> (String, bool) {
    let ty = memory_type(ins.memory_size()).unwrap_or(F80);
    let text = ctx.op(state, ins, index);
    let address = crate::float_alu::address::known(ctx, state, ins);
    let bytes = address.and_then(|va| read_only_bytes(ctx.image, va, ins.memory_size().size()));
    let constant = bytes.and_then(|bytes| match ty {
        F32 => Some(float_literal(u32::from_le_bytes(bytes.try_into().ok()?))),
        F64 => Some(double_literal(u64::from_le_bytes(bytes.try_into().ok()?))),
        F80 => Some(literal::text(bytes.try_into().ok()?)),
        _ => None,
    });
    if let Some(constant) = constant {
        return (constant, false);
    }
    let access = typed(&text, ty);
    // A variable can have another type than the instruction reads.
    let text = if access == text && !text.starts_with(&format!("*({ty} *)")) {
        if ty.starts_with('i') {
            format!("({ty}){}", crate::simplify::grouped(&text))
        } else {
            crate::float_alu::slot_number(ctx, ins, text)
        }
    } else {
        access
    };
    let load = !is_fixed(ctx, state, ins, &text);
    (text, load)
}

/// The C operator of an x87 arithmetic instruction, and whether its operands are reversed.
const fn arithmetic(mnemonic: M) -> Option<(&'static str, bool)> {
    Some(match mnemonic {
        M::Fadd | M::Fiadd | M::Faddp => ("+", false),
        M::Fsub | M::Fisub | M::Fsubp => ("-", false),
        M::Fsubr | M::Fisubr | M::Fsubrp => ("-", true),
        M::Fmul | M::Fimul | M::Fmulp => ("*", false),
        M::Fdiv | M::Fidiv | M::Fdivp => ("/", false),
        M::Fdivr | M::Fidivr | M::Fdivrp => ("/", true),
        _ => return None,
    })
}

/// The constant that an instruction pushes.
const fn constant(mnemonic: M) -> Option<&'static str> {
    Some(match mnemonic {
        M::Fldz => "0.0",
        M::Fld1 => "1.0",
        M::Fldpi => "M_PIl",
        M::Fldl2e => "M_LOG2El",
        M::Fldln2 => "M_LN2l",
        M::Fldl2t => "3.3219280948873623478L",
        M::Fldlg2 => "0.301029995663981195214L",
        _ => return None,
    })
}

/// The condition of `fcmovcc`.
const fn moves_if(mnemonic: M) -> Option<ConditionCode> {
    Some(match mnemonic {
        M::Fcmovb => ConditionCode::b,
        M::Fcmove => ConditionCode::e,
        M::Fcmovbe => ConditionCode::be,
        M::Fcmovu => ConditionCode::p,
        M::Fcmovnb => ConditionCode::ae,
        M::Fcmovne => ConditionCode::ne,
        M::Fcmovnbe => ConditionCode::a,
        M::Fcmovnu => ConditionCode::np,
        _ => return None,
    })
}

/// What an instruction without operands computes from `st(0)`, `x`, and `st(1)`, `y`, and how many values it
/// pops. `math.h` has a function for each.
fn function(mnemonic: M, x: &str, y: &str) -> Option<(String, usize)> {
    Some(match mnemonic {
        M::Fabs => (format!("fabsl({x})"), 0),
        M::Fsqrt => (format!("sqrtl({x})"), 0),
        M::Fsin => (format!("sinl({x})"), 0),
        M::Fcos => (format!("cosl({x})"), 0),
        M::F2xm1 => (format!("expm1l(({x} * M_LN2l))"), 0),
        M::Fprem => (format!("fmodl({x}, {y})"), 0),
        M::Fprem1 => (format!("remainderl({x}, {y})"), 0),
        M::Fpatan => (format!("atan2l({y}, {x})"), 1),
        M::Fyl2x => (format!("({y} * log2l({x}))"), 1),
        M::Fyl2xp1 => (format!("({y} * (log1pl({x}) / M_LN2l))"), 1),
        _ => return None,
    })
}

/// `x` times two to the power of `y` without its fraction. An exponent past 32 bits still gives an infinity or a
/// zero, which `ldexpl` cannot say (#588).
fn scaled(ctx: &FnCtx<'_>, x: &str, y: &str) -> String {
    let from = y.strip_prefix("fp_").and_then(|ip| u64::from_str_radix(ip, 16).ok());
    let bits = if ctx.image.metadata.i386 { 32 } else { 64 };
    let made = from.and_then(|ip| {
        let code = ctx.image.read(ip, 15).or_else(|| ctx.image.read(ip, 2))?;
        Some(iced_x86::Decoder::with_ip(bits, code, ip, iced_x86::DecoderOptions::NONE).decode())
    });
    match made {
        Some(ins) if ins.mnemonic() == M::Fild && ins.memory_size() != MemorySize::Int64 => {
            format!("ldexpl({x}, (i32){y})")
        }
        Some(ins) if matches!(ins.mnemonic(), M::Fild | M::Frndint) => format!("scalbl({x}, {y})"),
        _ => format!("scalbl({x}, truncl({y}))"),
    }
}

/// The value `text` under a name of its own, `part` telling two results apart.
fn named(ins: &Instruction, part: &str, text: &str, block: &mut Block) -> String {
    let name = format!("fp_{:x}{part}", ins.ip());
    block.stmts.push(format!("{F80} {name} = {text};"));
    name
}

/// How `ins` rounds, when it is not to the nearest number.
fn mode(ctx: &FnCtx<'_>, ins: &Instruction) -> Option<Mode> {
    ctx.ssa.fpu.as_ref().and_then(|stack| stack.modes.get(&ins.ip()).copied())
}

/// The value that an instruction rounds to a whole number and stores.
fn whole(ctx: &FnCtx<'_>, ins: &Instruction, value: &str) -> String {
    let ty = memory_type(ins.memory_size()).unwrap_or("i64");
    match mode(ctx, ins) {
        Some(Mode::Zero) => format!("({ty}){value}"),
        _ if ins.mnemonic() == M::Fisttp => format!("({ty}){value}"),
        Some(mode) => format!("({ty}){}({value})", mode.function()),
        None if ty == "i64" => format!("llrintl({value})"),
        None => format!("({ty})llrintl({value})"),
    }
}

/// `fst`, `fstp` and the stores of whole numbers.
fn store(ctx: &FnCtx<'_>, state: &mut State, ins: &Instruction, ins_idx: usize, block: &mut Block) {
    let value = peek(state, 0);
    let integer = matches!(ins.mnemonic(), M::Fist | M::Fistp | M::Fisttp);
    if ins.op0_kind() == OpKind::Memory {
        let value = if integer { whole(ctx, ins, &value) } else { value };
        let short = memory_type(ins.memory_size()).filter(|ty| matches!(*ty, F32 | F64) && is_long(&value));
        let passed = short.map_or_else(|| value.clone(), |ty| format!("({ty}){value}"));
        crate::i386::outgoing::put(ctx, state, ins, &passed);
        let before = block.stmts.len();
        let _ = assign(ctx, state, ins, ins_idx, value, &mut block.stmts);
        let mode = mode(ctx, ins).filter(|_| !integer);
        if let (Some(mode), Some(line)) = (mode, block.stmts.get_mut(before..).and_then(<[String]>::last_mut)) {
            line.push_str(mode.note());
        }
    } else if let Some(index) = st_index(ins.op0_register()).filter(|&index| index > 0) {
        set(state, index, value);
    }
}

/// Compares `st(0)` with the operand of `ins`, or with `st(1)`.
fn compared(ctx: &FnCtx<'_>, state: &mut State, ins: &Instruction) -> (String, String) {
    let other = match (0..ins.op_count()).find(|&index| ins.op_kind(index) == OpKind::Memory) {
        _ if ins.mnemonic() == M::Ftst => "0.0".to_owned(),
        Some(index) => memory(ctx, state, ins, index).0,
        None => {
            let index = (0..ins.op_count()).filter_map(|index| st_index(ins.op_register(index))).max().unwrap_or(1);
            peek(state, index)
        }
    };
    (peek(state, 0), other)
}

/// Lifts one x87 instruction, or a test of the status word; false for one that is neither.
pub fn step(ctx: &FnCtx<'_>, state: &mut State, ins: &Instruction, ins_idx: usize, block: &mut Block) -> bool {
    if !is_x87(ins) {
        return state.fpu_status.is_some() && status::step(ctx, state, ins, ins_idx);
    }
    let mnemonic = ins.mnemonic();
    let depth = state.x87.len();
    let moves = ins.fpu_stack_increment_info().increment();
    if !lift(ctx, state, ins, ins_idx, block) {
        // The stack moves on under an instruction that stays a comment.
        crate::bit_ops::comment(ctx, state, ins, block);
        crate::string_ops::name_results(ctx, state, ins, ins_idx, block);
        if !matches!(mnemonic, M::Fnstsw | M::Fstsw) {
            state.fpu_status = None;
        }
        for at in 0..usize::try_from(-moves).unwrap_or(0) {
            let name = named(ins, if at == 0 { "" } else { "_1" }, &format!("st{at}"), block);
            state.x87.push(name);
        }
    }
    // `st(0)` goes when the instruction pops.
    let pops = usize::try_from(moves).unwrap_or(0);
    if pops > 0 && mnemonic != M::Fincstp {
        state.x87.truncate(depth.saturating_sub(pops));
    }
    true
}

/// Lifts an instruction that computes a value from the top of the stack, a register or memory.
fn compute(ctx: &FnCtx<'_>, state: &mut State, ins: &Instruction, block: &mut Block) -> bool {
    let mnemonic = ins.mnemonic();
    if let Some((operator, reversed)) = arithmetic(mnemonic) {
        let from_memory = (0..ins.op_count()).find(|&index| ins.op_kind(index) == OpKind::Memory);
        let registers: Vec<usize> = (0..ins.op_count()).filter_map(|index| st_index(ins.op_register(index))).collect();
        // `op st, mem` and `op st, st(i)` write st(0); `op st(i), st` and the `p` forms write st(i).
        let (target, source) = match (from_memory, registers.as_slice()) {
            (Some(index), _) => (0, memory(ctx, state, ins, index).0),
            (None, [target, source]) => (*target, peek(state, *source)),
            (None, [source]) => (0, peek(state, *source)),
            _ => (1, peek(state, 0)),
        };
        let current = peek(state, target);
        let long = is_long(&current) || from_memory.is_none() && is_long(&source);
        let (left, right) = if reversed { (source, current) } else { (current, source) };
        let cast = if long { "" } else { "(f80)" };
        let value = named(ins, "", &format!("({cast}{left} {operator} {right})"), block);
        set(state, target, value);
    } else if let Some(constant) = constant(mnemonic) {
        state.x87.push(constant.to_owned());
    } else if let Some(cc) = moves_if(mnemonic) {
        let conditions = (cond_expr(cc, state.flags.as_ref()), neg_cond_expr(cc, state.flags.as_ref()));
        let other = peek(state, st_index(ins.op1_register()).unwrap_or(1));
        let choice = crate::simplify::simplify_ternary((&conditions.0, &conditions.1), &other, &peek(state, 0));
        let value = named(ins, "", &choice, block);
        set(state, 0, value);
    } else if mnemonic == M::Fscale {
        let text = scaled(ctx, &peek(state, 0), &peek(state, 1));
        let value = named(ins, "", &text, block);
        set(state, 0, value);
    } else if let Some((text, pops)) = function(mnemonic, &peek(state, 0), &peek(state, 1)) {
        let value = named(ins, "", &text, block);
        set(state, pops, value);
        if matches!(mnemonic, M::Fprem | M::Fprem1) {
            state.fpu_status = Some(Status::Whole);
        }
    } else {
        return false;
    }
    true
}

/// The lines and the values of one x87 instruction, with the stack as it is before a pop.
fn lift(ctx: &FnCtx<'_>, state: &mut State, ins: &Instruction, ins_idx: usize, block: &mut Block) -> bool {
    if compute(ctx, state, ins, block) {
        return true;
    }
    let mnemonic = ins.mnemonic();
    let from_memory = (0..ins.op_count()).find(|&index| ins.op_kind(index) == OpKind::Memory);
    match mnemonic {
        M::Fld | M::Fild => {
            let value = match from_memory {
                Some(index) => match memory(ctx, state, ins, index) {
                    (load, true) => named(ins, "", &load, block),
                    (constant, false) => constant,
                },
                None => peek(state, st_index(ins.op0_register()).unwrap_or(0)),
            };
            state.x87.push(value);
        }
        M::Fchs => {
            let value = peek(state, 0);
            let negated = crate::brackets::negate(&value);
            let value = if is_long(&value) { named(ins, "", &format!("({negated})"), block) } else { negated };
            set(state, 0, value);
        }
        M::Frndint => {
            let function = mode(ctx, ins).map_or("rintl", Mode::function);
            let value = named(ins, "", &format!("{function}({})", peek(state, 0)), block);
            set(state, 0, value);
        }
        M::Fsincos | M::Fptan => {
            let angle = peek(state, 0);
            let (first, second) = if mnemonic == M::Fptan {
                (format!("tanl({angle})"), "1.0".to_owned())
            } else {
                (format!("sinl({angle})"), named(ins, "_1", &format!("cosl({angle})"), block))
            };
            let value = named(ins, "", &first, block);
            set(state, 0, value);
            state.x87.push(second);
            state.fpu_status = Some(Status::Whole);
        }
        M::Fxtract => {
            let value = peek(state, 0);
            let exponent = named(ins, "", &format!("logbl({value})"), block);
            let part = named(ins, "_1", &format!("ldexpl({value}, -(i32){exponent})"), block);
            set(state, 0, exponent);
            state.x87.push(part);
        }
        M::Fxch => {
            let other = (0..ins.op_count()).filter_map(|index| st_index(ins.op_register(index))).max().unwrap_or(1);
            let (top, that) = (peek(state, 0), peek(state, other));
            set(state, 0, that);
            set(state, other, top);
        }
        M::Fst | M::Fstp | M::Fist | M::Fistp | M::Fisttp => store(ctx, state, ins, ins_idx, block),
        M::Fcomi | M::Fucomi | M::Fcomip | M::Fucomip => {
            let (one, other) = compared(ctx, state, ins);
            state.flags = Some(Flags::float_cmp(one, other));
        }
        M::Fcom | M::Fcomp | M::Fcompp | M::Fucom | M::Fucomp | M::Fucompp | M::Ficom | M::Ficomp | M::Ftst => {
            let (one, other) = compared(ctx, state, ins);
            state.fpu_status = Some(Status::Compared(one, other));
        }
        M::Fnstsw | M::Fstsw => {
            let Some(status) = &state.fpu_status else { return false };
            if ins.op0_kind() == OpKind::Register && status::is_only_tested(ctx, ins_idx, status) {
                return true;
            }
            let Some(text) = status::text(status) else { return false };
            let _ = assign(ctx, state, ins, ins_idx, text, &mut block.stmts);
        }
        // `ffree st(0); fincstp` pops.
        M::Fincstp => {
            state.x87.pop();
        }
        // A word that only comes back to `fldcw` needs no line.
        M::Fnstcw | M::Fstcw if ctx.ssa.fpu.as_ref().is_some_and(|stack| stack.makes_word(ins.ip())) => {}
        M::Fnstcw | M::Fstcw => {
            let _ = assign(ctx, state, ins, ins_idx, "fnstcw()".to_owned(), &mut block.stmts);
        }
        // Control words, and stack housekeeping: no value changes.
        M::Fldcw | M::Wait | M::Fnclex | M::Fclex | M::Ffree | M::Ffreep | M::Fnop => {}
        M::Fninit | M::Finit => state.x87.clear(),
        _ => return false,
    }
    true
}

/// Whether the lifter keeps what the comparison `mnemonic` makes as the flags.
pub const fn sets_flags(mnemonic: M) -> bool {
    matches!(mnemonic, M::Fcomi | M::Fucomi | M::Fcomip | M::Fucomip | M::Sahf)
}

#[cfg(test)]
mod tests {
    use super::typed;

    #[test]
    fn accesses_get_the_type_of_the_instruction() {
        assert_eq!(typed("*(u64 *)(rax + 8)", "f80"), "*(f80 *)(rax + 8)");
        assert_eq!(typed("((u64 *)arg_0)[v_1]", "f64"), "((f64 *)arg_0)[v_1]");
        assert_eq!(typed("slot_78", "f64"), "slot_78");
    }
}
