/*
 * XRef — AArch64 pseudo-C: widths, extensions, bit fields and long products
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! An instruction on `w` registers computes 32 bits and clears the upper half of its result. One on `x`
//! registers computes 64 bits, where C computes with two `u32` in 32. The casts here say which one it was.

use yaxpeax_arm::armv8::a64::{Instruction, Opcode, Operand, SIMDSizeCode, ShiftStyle, SizeCode};

use super::compare::condition;
use super::insn::{binary, bits, parse_number, signed_value, value};
use super::state::{State, Value, trim};
use crate::brackets::negate;
use crate::c_types::cast;
use crate::float_alu::fused::Fma;

fn with(source: &Value, text: String) -> Value {
    Value { text, ..source.clone() }
}

/// `value` as a register of `bits` bits holds it: the rest of a longer value is cut.
pub fn exact(state: &State, value: Value, bits: u8) -> Value {
    if state.types.is_wide(&value.text, bits) { with(&value, cast(&value.text, "u", bits)) } else { value }
}

/// What the first operand of `instruction` holds when it gets `value`.
pub fn held(state: &State, instruction: &Instruction, value: Value) -> Value {
    let (Operand::Register(SizeCode::W, register) | Operand::RegisterOrSP(SizeCode::W, register)) =
        instruction.operands[0]
    else {
        return value;
    };
    // The bits of a number in floating point are no number.
    let moves = instruction.operands.iter().any(|operand| matches!(operand, Operand::SIMDRegister(..)));
    if moves || matches!(instruction.opcode, Opcode::FMOV) {
        return value;
    }
    // Read as a whole, the register has zeros above, and an `int` below 0 has not.
    let read_whole = state.types.declared_bits(&format!("x{register}")).is_none_or(|bits| bits > 32);
    if read_whole && (state.types.is_negative(&value.text) || state.types.is_call(&value.text)) {
        return match parse_number(value.text.trim_start_matches('-')) {
            Some(number) => with(&value, format!("{:#x}", number.wrapping_neg() & 0xffff_ffff)),
            None => with(&value, cast(&value.text, "u", 32)),
        };
    }
    exact(state, value, 32)
}

/// The second operand of a sum: `add x12, x11, w10` takes the low half of `x10`.
pub fn second(state: &State, instruction: &Instruction) -> Value {
    let ops = &instruction.operands;
    let operand = &ops[2];
    match *operand {
        Operand::RegShift(ShiftStyle::LSL | ShiftStyle::UXTX | ShiftStyle::UXTW, amount, SizeCode::W, register)
            if bits(&ops[0]) == 64 && register < 31 =>
        {
            let low = exact(state, state.read(usize::from(register)), 32);
            // An `int` below 0 would go on with its sign.
            let negative = state.types.is_negative(&low.text);
            let low = if negative { with(&low, cast(&low.text, "u", 32)) } else { low };
            if amount == 0 { low } else { extended(&low, ShiftStyle::UXTW, amount) }
        }
        _ => value(state, operand),
    }
}

/// `value`, which an instruction with the operand `result` computes.
pub fn computed(state: &State, result: &Operand, value: Value) -> Value {
    if bits(result) == 64 { with(&value, state.types.computed(&value.text)) } else { value }
}

/// `adc` and `sbc`: a sum with the carry of the last one, and a difference with what that borrowed.
pub fn with_carry(state: &State, instruction: &Instruction) -> Value {
    let ops = &instruction.operands;
    let (op, code) = if instruction.opcode == Opcode::ADC { ("+", 2) } else { ("-", 3) };
    let (a, b) = (value(state, &ops[1]), value(state, &ops[2]));
    let carry = Value { text: format!("({})", condition(state, code)), ..super::compare::depends(state) };
    let sum = if b.text == "0" { a } else { binary(&a, op, &b) };
    computed(state, &ops[0], binary(&sum, op, &carry))
}

/// `clz`, `rbit` and `rev16` by their names in `arm_acle.h`, and `rev` as x86-64 listings have it.
pub fn turned_around(state: &State, instruction: &Instruction) -> Value {
    let ops = &instruction.operands;
    let width = bits(&ops[1]);
    let of = value(state, &ops[1]);
    let (name, long) = match instruction.opcode {
        Opcode::CLZ => ("__clz", "ll"),
        Opcode::RBIT => ("__rbit", "ll"),
        Opcode::REV16 => ("__rev16", "ll"),
        _ => ("__builtin_bswap", ""),
    };
    let size = if name == "__builtin_bswap" { width.to_string() } else { String::new() };
    let long = if width == 64 { long } else { "" };
    let text = state.types.as_number(&of.text, false, width);
    with(&of, format!("{name}{long}{size}({})", trim(&text)))
}

/// `ror` by a register, which the processor takes modulo the width.
pub fn turned_by(state: &State, instruction: &Instruction) -> Value {
    let ops = &instruction.operands;
    let width = bits(&ops[0]);
    let (of, by) = (signed_value(state, &ops[1], false), value(state, &ops[2]));
    let places = |sign: &str| Value { text: format!("({sign}{} & {})", by.text, width - 1), ..by.clone() };
    let up = binary(&of, "<<", &places("-"));
    let up = with(&up, state.types.computed_in(&up.text, u32::from(width)));
    let down = with(&of, state.types.moved_down(&of.text, false, width, &by.text));
    binary(&binary(&down, ">>", &places("")), "|", &up)
}

/// `~value` for an instruction with the operand `result`.
pub fn inverted(state: &State, result: &Operand, value: &Value) -> Value {
    computed(state, result, with(value, format!("~{}", value.text)))
}

/// A register that an instruction extends and then shifts: `w1, sxtw #2`.
pub fn extended(base: &Value, style: ShiftStyle, amount: u8) -> Value {
    let (kind, width) = match style {
        ShiftStyle::UXTB => ("u", 8),
        ShiftStyle::UXTH => ("u", 16),
        ShiftStyle::SXTB => ("i", 8),
        ShiftStyle::SXTH => ("i", 16),
        ShiftStyle::SXTW => ("i", 32),
        _ => ("u", 32),
    };
    let text = cast(&base.text, kind, width);
    // A byte or a word keeps clear of the sign bit when it moves by 4 places at most.
    let long = if width == 32 && amount > 0 { format!("({kind}64){text}") } else { text };
    with(base, if amount == 0 { long } else { format!("({long} << {amount})") })
}

/// `smull`, `umull` and the forms that add to or take from another value: a product of 64 bits.
pub fn long_product(state: &State, instruction: &Instruction) -> Value {
    use Opcode as O;
    let ops = &instruction.operands;
    let signed = matches!(instruction.opcode, O::SMADDL | O::SMSUBL | O::SMULL);
    let [a, b] = [1, 2].map(|operand| signed_value(state, &ops[operand], signed));
    let product = binary(&a, "*", &b);
    let product = with(&product, state.types.computed(&product.text));
    let accumulates = matches!(instruction.opcode, O::SMADDL | O::UMADDL | O::SMSUBL | O::UMSUBL);
    let addend = if accumulates { value(state, &ops[3]) } else { Value::constant("0") };
    let sum = accumulated(&addend, matches!(instruction.opcode, O::SMSUBL | O::UMSUBL), &product);
    if accumulates { with(&sum, state.types.computed(&sum.text)) } else { sum }
}

/// `addend + product`, or `addend - product`; without the 0 that `mul` and `mneg` have there.
pub fn accumulated(addend: &Value, minus: bool, product: &Value) -> Value {
    match (minus, addend.text.as_str()) {
        (false, "0") => product.clone(),
        (true, "0") => with(product, negate(&product.text)),
        (false, _) => binary(addend, "+", product),
        (true, _) => binary(addend, "-", product),
    }
}

/// The factor for a count of bits behind the point.
fn places(instruction: &Instruction) -> Option<String> {
    match instruction.operands[2] {
        Operand::Immediate(places) => Some(format!("{:?}", f64::from(places).exp2())),
        Operand::Imm16(places) => Some(format!("{:?}", f64::from(places).exp2())),
        _ => None,
    }
}

/// `scvtf`, `fcvtzs` and the others between integers and numbers in floating point. A count of bits behind the
/// point is a power of two.
pub fn converted(state: &State, instruction: &Instruction) -> Value {
    use Opcode as O;
    let ops = &instruction.operands;
    // `fcvtzs d0, d0; scvtf d0, d0` keeps the integer in a SIMD register.
    let simd = |operand: &Operand| matches!(operand, Operand::SIMDRegister(..));
    if simd(&ops[0]) && simd(&ops[1]) && instruction.opcode != O::FCVT {
        return super::floats::converted_there(state, instruction, places(instruction));
    }
    let ty = match (&ops[0], instruction.opcode) {
        (Operand::SIMDRegister(SIMDSizeCode::S, _), _) => "f32",
        (Operand::SIMDRegister(..), _) => "f64",
        (Operand::Register(SizeCode::W, _), O::FCVTZU) => "u32",
        (Operand::Register(SizeCode::W, _), _) => "i32",
        (_, O::FCVTZU) => "u64",
        _ => "i64",
    };
    let from_integer = matches!(ops[1], Operand::Register(..));
    let source =
        if from_integer { signed_value(state, &ops[1], instruction.opcode == O::SCVTF) } else { value(state, &ops[1]) };
    let text = match places(instruction) {
        None => format!("({ty}){}", source.text),
        Some(scale) if from_integer => format!("(({ty}){} / {scale})", source.text),
        Some(scale) => format!("({ty})({} * {scale})", source.text),
    };
    with(&source, text)
}

/// `fmadd` and the like: a product and a sum that are rounded once.
pub fn fused(state: &State, instruction: &Instruction) -> Value {
    use Opcode as O;
    let ops = &instruction.operands;
    let [a, b] = [1, 2].map(|operand| value(state, &ops[operand]));
    let product = binary(&a, "*", &b);
    if instruction.opcode == O::FNMUL {
        return with(&product, negate(&product.text));
    }
    let addend = value(state, &ops[3]);
    let ty = if matches!(ops[0], Operand::SIMDRegister(SIMDSizeCode::S, _)) { "f32" } else { "f64" };
    let fused = Fma {
        order: [0; 3],
        negate: matches!(instruction.opcode, O::FMSUB | O::FNMADD),
        subtract: matches!(instruction.opcode, O::FNMADD | O::FNMSUB),
        ty,
    };
    with(&binary(&product, "+", &addend), fused.expression([trim(&a.text), trim(&b.text), trim(&addend.text)]))
}

/// `smulh` and `umulh`: the upper half of a product of 128 bits.
pub fn high_product(state: &State, instruction: &Instruction) -> Value {
    let ops = &instruction.operands;
    let kind = if instruction.opcode == Opcode::SMULH { "i" } else { "u" };
    let [a, b] = [1, 2].map(|operand| value(state, &ops[operand]));
    let side = |value: &Value| format!("({kind}128){}", cast(&value.text, kind, 64));
    let text = format!("(u64)(({} * {}) >> 64)", side(&a), side(&b));
    with(&binary(&a, "*", &b), text)
}

/// `ubfm` and `sbfm` as the shift, extension or field that they encode.
pub fn bitfield(state: &State, instruction: &Instruction, rotate: u32, top: u32) -> Value {
    let ops = &instruction.operands;
    let (signed, bits) = (instruction.opcode == Opcode::SBFM, u32::from(bits(&ops[0])));
    let source = value(state, &ops[1]);
    let s = source.text.as_str();
    let kind = if signed { "i" } else { "u" };
    let width = top + 1;
    // The low `width` bits of the source as a number.
    let field = |width: u32| match u8::try_from(width) {
        Ok(width @ (8 | 16 | 32)) => Some(cast(s, kind, width)),
        _ if signed => None,
        _ => Some(format!("({s} & {:#x})", (1_u64 << width) - 1)),
    };
    let text = if rotate == 0 && width < bits {
        field(width)
    } else if width == bits {
        // A shift to the right keeps the sign or not (`asr`, `lsr`).
        let shifted = state.types.moved_down(s, signed, u8::try_from(bits).unwrap_or(64), &rotate.to_string());
        Some(if rotate == 0 { shifted } else { format!("({shifted} >> {rotate})") })
    } else if !signed && width == rotate {
        Some(state.types.computed_in(&format!("({s} << {})", bits - rotate), bits))
    } else if width > rotate {
        let mask = (1_u64 << (width - rotate)) - 1;
        let shifted = || state.types.moved_down(s, false, u8::try_from(bits).unwrap_or(64), &rotate.to_string());
        (!signed).then(|| format!("(({} >> {rotate}) & {mask:#x})", shifted()))
    } else {
        let left = bits - rotate;
        field(width).map(|field| state.types.computed_in(&format!("({field} << {left})"), bits))
    };
    // A signed field that no type holds goes up to the sign bit and down again.
    let text = text.unwrap_or_else(|| {
        let up = bits - width;
        let down = if width >= rotate { up + rotate } else { up + rotate - bits };
        let up = state.types.computed_in(&format!("({s} << {up})"), bits);
        format!("((i{bits}){up} >> {down})")
    });
    with(&source, text)
}

/// `value` turned to the right by `places` of `width` bits; with another value for the bits that come in from
/// above it is `extr`.
pub fn turned(state: &State, (above, value): (&Value, &Value), places: u32, width: u32) -> Value {
    if places == 0 {
        return value.clone();
    }
    let down = state.types.moved_down(&value.text, false, u8::try_from(width).unwrap_or(64), &places.to_string());
    let up = state.types.computed_in(&format!("({} << {})", above.text, width - places), width);
    with(&binary(above, "|", value), format!("(({down} >> {places}) | {up})"))
}

/// `bfm`: the bits of the first operand that the field of the second one replaces.
pub fn inserted(state: &State, instruction: &Instruction, rotate: u32, top: u32) -> Value {
    let ops = &instruction.operands;
    let bits = u32::from(bits(&ops[0]));
    let (old, new) = (value(state, &ops[0]), value(state, &ops[1]));
    let new_text = trim(&new.text);
    let new_text = if new_text.contains(' ') { format!("({new_text})") } else { new_text.to_owned() };
    // `bfxil` takes a field from the middle, `bfi` puts one there.
    let (width, from, to) = if top >= rotate { (top + 1 - rotate, rotate, 0) } else { (top + 1, 0, bits - rotate) };
    let mask = u64::MAX >> (64 - width);
    let part = match (from, to) {
        (0, 0) => format!("({new_text} & {mask:#x})"),
        (from, 0) => format!("(({} >> {from}) & {mask:#x})", signed_value(state, &ops[1], false).text),
        (_, to) => state.types.computed_in(&format!("(({new_text} & {mask:#x}) << {to})"), bits),
    };
    let kept = !(mask << to) & (u64::MAX >> (64 - bits));
    with(&binary(&old, "|", &new), format!("(({} & {kept:#x}) | {part})", old.text))
}
