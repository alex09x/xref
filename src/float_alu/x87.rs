/*
 * XRef — x87 floating-point instructions in pseudo-C (#283)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! The x87 unit works on a stack of eight registers: `fld` pushes, arithmetic works on `st(0)`
//! and another register or memory, the `p` forms pop, and `fst`/`fstp` store. Free Pascal still
//! uses it for `Extended` values and constants. Each stack entry is kept as an expression, so a
//! sequence like `fld; fld; fmulp; fstp [x]` reads `x = a * b`.

use iced_x86::{Instruction, Mnemonic as M, OpKind, Register};

use super::{F32, F64, double_literal, float_literal, read_only_bytes};
use crate::c_step::{FnCtx, assign};
use crate::expr::State;

/// `st(index)`, or its name when the stack entry was set before this block.
fn peek(state: &State, index: usize) -> String {
    state
        .x87
        .len()
        .checked_sub(index + 1)
        .and_then(|at| state.x87.get(at).cloned())
        .unwrap_or_else(|| format!("st{index}"))
}

fn set(state: &mut State, index: usize, value: String) {
    if let Some(at) = state.x87.len().checked_sub(index + 1) {
        state.x87[at] = value;
    }
}

fn pop(state: &mut State) -> String {
    state.x87.pop().unwrap_or_else(|| "st0".to_owned())
}

/// The stack index of an `ST(i)` register operand.
fn st_index(register: Register) -> Option<usize> {
    let index = register as usize;
    let base = Register::ST0 as usize;
    (index >= base && index <= base + 7).then(|| index - base)
}

/// An x87 80-bit extended value as the nearest double.
pub fn extended(bytes: &[u8; 10]) -> f64 {
    let mantissa = u64::from_le_bytes(bytes[..8].try_into().unwrap_or_default());
    let top = u16::from_le_bytes([bytes[8], bytes[9]]);
    let negative = top & 0x8000 != 0;
    let exponent = i32::from(top & 0x7fff);
    let value = if exponent == 0x7fff {
        if mantissa << 1 == 0 { f64::INFINITY } else { f64::NAN }
    } else {
        // The integer bit is explicit: the value is mantissa * 2^(exponent - 16383 - 63).
        #[allow(clippy::cast_precision_loss)]
        let mantissa = mantissa as f64;
        mantissa * 2_f64.powi(exponent - 16383 - 63)
    };
    if negative { -value } else { value }
}

/// A memory operand as a value of its float or integer width: a constant when the bytes are
/// read-only data, else the access typed.
fn memory(ctx: &FnCtx<'_>, state: &mut State, ins: &Instruction, index: u32, integer: bool) -> String {
    let size = ins.memory_size().size();
    let text = ctx.op(state, ins, index);
    let address = super::rip_memory_address(ins).or_else(|| {
        (ins.memory_base() == Register::None && ins.memory_index() == Register::None)
            .then(|| ins.memory_displacement64())
    });
    if !integer && let Some(bytes) = address.and_then(|va| read_only_bytes(ctx.image, va, size)) {
        match size {
            4 => return float_literal(u32::from_le_bytes(bytes.try_into().unwrap_or_default())),
            8 => return double_literal(u64::from_le_bytes(bytes.try_into().unwrap_or_default())),
            10 => return double_literal(extended(bytes.try_into().unwrap_or(&[0; 10])).to_bits()),
            _ => {}
        }
    }
    let ty = match (integer, size) {
        (true, 2) => "i16",
        (true, 4) => "i32",
        (true, _) => "i64",
        (false, 4) => F32,
        (false, 8) => F64,
        _ => "f80",
    };
    typed(&text, ty)
}

/// `*(u64 *)(p)` as `*(ty *)(p)`; another expression (a stack slot) as it is.
fn typed(text: &str, ty: &str) -> String {
    text.strip_prefix("*(")
        .and_then(|rest| rest.split_once(" *)"))
        .filter(|(old, _)| old.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'))
        .map_or_else(|| text.to_owned(), |(_, rest)| format!("*({ty} *){rest}"))
}

/// The C operator of an x87 arithmetic instruction, and whether its operands are reversed.
const fn arithmetic(mnemonic: M) -> Option<(&'static str, bool, bool)> {
    // (operator, reversed, pops)
    Some(match mnemonic {
        M::Fadd | M::Fiadd => ("+", false, false),
        M::Faddp => ("+", false, true),
        M::Fsub | M::Fisub => ("-", false, false),
        M::Fsubp => ("-", false, true),
        M::Fsubr | M::Fisubr => ("-", true, false),
        M::Fsubrp => ("-", true, true),
        M::Fmul | M::Fimul => ("*", false, false),
        M::Fmulp => ("*", false, true),
        M::Fdiv | M::Fidiv => ("/", false, false),
        M::Fdivp => ("/", false, true),
        M::Fdivr | M::Fidivr => ("/", true, false),
        M::Fdivrp => ("/", true, true),
        _ => return None,
    })
}

/// Lifts one x87 instruction; false for one this does not read.
pub fn step(
    ctx: &FnCtx<'_>,
    state: &mut State,
    ins: &Instruction,
    ins_idx: usize,
    block: &mut crate::cfg::Block,
) -> bool {
    let mnemonic = ins.mnemonic();
    let memory_index = (0..ins.op_count()).find(|&i| ins.op_kind(i) == OpKind::Memory);
    let registers: Vec<usize> = (0..ins.op_count())
        .filter(|&i| ins.op_kind(i) == OpKind::Register)
        .filter_map(|i| st_index(ins.op_register(i)))
        .collect();
    let integer = matches!(mnemonic, M::Fild | M::Fiadd | M::Fisub | M::Fisubr | M::Fimul | M::Fidiv | M::Fidivr);
    if let Some((operator, reversed, pops)) = arithmetic(mnemonic) {
        // `op st, mem` and `op st, st(i)` write st(0); `op st(i), st` and the `p` forms write st(i).
        let (target, source) = match (memory_index, registers.as_slice()) {
            (Some(index), _) => (0, memory(ctx, state, ins, index, integer)),
            (None, [target, source]) => (*target, peek(state, *source)),
            (None, [source]) => (0, peek(state, *source)),
            _ => (1, peek(state, 0)),
        };
        let current = peek(state, target);
        let value = if reversed {
            format!("({source} {operator} {current})")
        } else {
            format!("({current} {operator} {source})")
        };
        set(state, target, value);
        if pops {
            pop(state);
        }
        return true;
    }
    match mnemonic {
        M::Fld => {
            let value = match memory_index {
                Some(index) => memory(ctx, state, ins, index, false),
                None => peek(state, registers.first().copied().unwrap_or(0)),
            };
            state.x87.push(value);
        }
        M::Fild => {
            let value = memory_index
                .map_or_else(|| "st0".to_owned(), |index| format!("(f80)({})", memory(ctx, state, ins, index, true)));
            state.x87.push(value);
        }
        M::Fldz => state.x87.push("0.0".to_owned()),
        M::Fld1 => state.x87.push("1.0".to_owned()),
        M::Fldpi => state.x87.push("M_PI".to_owned()),
        M::Fldl2e => state.x87.push("M_LOG2E".to_owned()),
        M::Fldln2 => state.x87.push("M_LN2".to_owned()),
        M::Fchs => set(state, 0, format!("({})", crate::brackets::negate(&peek(state, 0)))),
        M::Fabs => set(state, 0, format!("fabsl({})", peek(state, 0))),
        M::Fsqrt => set(state, 0, format!("sqrtl({})", peek(state, 0))),
        M::Frndint => set(state, 0, format!("nearbyintl({})", peek(state, 0))),
        M::Fxch => {
            let other = registers.iter().copied().find(|&index| index != 0).unwrap_or(1);
            let (top, that) = (peek(state, 0), peek(state, other));
            set(state, 0, that);
            set(state, other, top);
        }
        M::Fst | M::Fstp | M::Fist | M::Fistp | M::Fisttp => {
            let value = peek(state, 0);
            let value = match mnemonic {
                M::Fist | M::Fistp => format!("lrintl({value})"),
                M::Fisttp => format!("(i64)({value})"),
                _ => value,
            };
            if memory_index.is_some() {
                let _ = assign(ctx, state, ins, ins_idx, value, &mut block.stmts);
            } else if let Some(&index) = registers.iter().find(|&&index| index != 0) {
                set(state, index, value);
            }
            if matches!(mnemonic, M::Fstp | M::Fistp | M::Fisttp) {
                pop(state);
            }
        }
        M::Fcomi | M::Fucomi | M::Fcomip | M::Fucomip => {
            let other = registers.iter().copied().find(|&index| index != 0).unwrap_or(1);
            state.flags = Some(crate::cond::Flags::float_cmp(peek(state, 0), peek(state, other)));
            if matches!(mnemonic, M::Fcomip | M::Fucomip) {
                pop(state);
            }
        }
        // Control and status words, and stack housekeeping: no value changes.
        M::Fldcw | M::Fnstcw | M::Fstcw | M::Wait | M::Fninit | M::Fnclex | M::Ffree | M::Fincstp | M::Fdecstp => {}
        _ => return false,
    }
    true
}

/// Whether the lifter keeps the comparison `mnemonic` makes as the flags.
pub const fn sets_flags(mnemonic: iced_x86::Mnemonic) -> bool {
    matches!(super::legacy(mnemonic), M::Ucomisd | M::Comisd | M::Ucomiss | M::Comiss)
        || matches!(mnemonic, M::Fcomi | M::Fucomi | M::Fcomip | M::Fucomip)
}

#[cfg(test)]
mod tests {
    use super::{extended, typed};

    #[test]
    fn extended_constants_and_typed_accesses() {
        // The integer bit is explicit: 1.0 is 0x8000... at the bias, 2.5 is 0xa000... one above it.
        assert!((extended(&[0, 0, 0, 0, 0, 0, 0, 0x80, 0xff, 0x3f]) - 1.0).abs() < f64::EPSILON);
        assert!((extended(&[0, 0, 0, 0, 0, 0, 0, 0xa0, 0x00, 0x40]) - 2.5).abs() < f64::EPSILON);
        assert!((extended(&[0, 0, 0, 0, 0, 0, 0, 0x80, 0xff, 0xbf]) + 1.0).abs() < f64::EPSILON);
        assert!(extended(&[0, 0, 0, 0, 0, 0, 0, 0x80, 0xff, 0x7f]).is_infinite());
        assert_eq!(typed("*(u64 *)(rax + 8)", "f80"), "*(f80 *)(rax + 8)");
        assert_eq!(typed("slot_78", "f64"), "slot_78");
    }
}
