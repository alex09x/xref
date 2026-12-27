/*
 * XRef — AArch64 pseudo-C: constants and bits of numbers in floating point
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! `mov x8, #0x4059000000000000; fmov d1, x8` puts the bits of 100.0 into `d1`. C would convert the integer,
//! so a constant reads as the number that has the bits, and any other value as `f64_from_bits(x)` (#562).

use yaxpeax_arm::armv8::a64::{Instruction, Opcode, Operand, SIMDSizeCode, SizeCode};

use super::insn::{parse_number, value};
use super::state::{State, Value, trim};
use crate::float_alu::{double_literal, float_literal, read_only_bytes};
use crate::image::Image;

/// The width of the number in a SIMD register operand.
pub const fn bits(operand: &Operand) -> u8 {
    if matches!(operand, Operand::SIMDRegister(SIMDSizeCode::S, _)) { 32 } else { 64 }
}

/// Whether `instruction` is a `movi` that clears a register.
pub fn is_zero(instruction: &Instruction) -> bool {
    let number = match instruction.operands[1] {
        Operand::Immediate(number) => Some(u64::from(number)),
        Operand::Imm16(number) | Operand::ImmShift(number, _) => Some(u64::from(number)),
        Operand::Imm64(number) => Some(number),
        _ => None,
    };
    instruction.opcode == Opcode::MOVI && number == Some(0)
}

/// `text` without the call of `name` around all of it.
fn inside<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    let argument = trim(text).strip_prefix(name)?;
    let inner = trim(argument);
    (inner.len() + 2 == argument.len()).then_some(inner)
}

/// The number that `fmov` moves: the bits of a general register, those of a SIMD register, or a copy.
fn moved(state: &State, instruction: &Instruction) -> Value {
    let (to, from) = (&instruction.operands[0], &instruction.operands[1]);
    let source = value(state, from);
    let simd = |operand: &Operand| matches!(operand, Operand::SIMDRegister(..));
    let text = match (to, from) {
        (Operand::SIMDRegister(SIMDSizeCode::S, _), Operand::ImmediateDouble(_)) => {
            source.text.parse::<f32>().map_or_else(|_| source.text.clone(), |number| float_literal(number.to_bits()))
        }
        (Operand::SIMDRegister(..), Operand::Register(..)) => {
            let (into, back) =
                if bits(to) == 32 { ("f32_from_bits", "f32_bits") } else { ("f64_from_bits", "f64_bits") };
            let literal = |number: u64| {
                if bits(to) == 64 { double_literal(number) } else { float_literal(u32::try_from(number).unwrap_or(0)) }
            };
            match (parse_number(&source.text), inside(&source.text, back)) {
                (Some(number), _) => literal(number),
                (None, Some(number)) => number.to_owned(),
                (None, None) => format!("{into}({})", trim(&source.text)),
            }
        }
        (Operand::Register(..), _) if simd(from) => {
            let (into, back) =
                if bits(from) == 32 { ("f32_bits", "f32_from_bits") } else { ("f64_bits", "f64_from_bits") };
            inside(&source.text, back).map_or_else(|| format!("{into}({})", trim(&source.text)), str::to_owned)
        }
        _ => return source,
    };
    Value { text, ..source }
}

/// `fcvtzs`, `scvtf` and their forms without a sign between a number and an integer that are both in SIMD
/// registers.
pub fn converted_there(state: &State, instruction: &Instruction, scale: Option<String>) -> Value {
    let source = value(state, &instruction.operands[1]);
    let width = bits(&instruction.operands[0]);
    let sign = if matches!(instruction.opcode, Opcode::SCVTF | Opcode::FCVTZS) { "i" } else { "u" };
    let text = if matches!(instruction.opcode, Opcode::SCVTF | Opcode::UCVTF) {
        let held = inside(&source.text, &format!("f{width}_from_bits")).map(str::to_owned);
        let held = held.unwrap_or_else(|| format!("f{width}_bits({})", trim(&source.text)));
        let cast = format!("({sign}{width})");
        let one = crate::brackets::is_one(&held);
        let held = if held.starts_with(&cast) || !one { held } else { format!("{cast}{held}") };
        let number = if one { format!("(f{width}){held}") } else { format!("(f{width}){cast}({held})") };
        scale.map_or_else(|| number.clone(), |scale| format!("({number} / {scale})"))
    } else {
        let number = scale.map_or_else(|| source.text.clone(), |scale| format!("({} * {scale})", source.text));
        format!("f{width}_from_bits(({sign}{width}){number})")
    };
    Value { text, ..source }
}

/// The function of `math.h` that rounds as `opcode` does.
const fn rounding(opcode: Opcode) -> Option<&'static str> {
    Some(match opcode {
        Opcode::FRINTM | Opcode::FCVTMS | Opcode::FCVTMU => "floor",
        Opcode::FRINTP | Opcode::FCVTPS | Opcode::FCVTPU => "ceil",
        Opcode::FRINTA | Opcode::FCVTAS | Opcode::FCVTAU => "round",
        Opcode::FRINTN | Opcode::FCVTNS | Opcode::FCVTNU => "roundeven",
        Opcode::FRINTZ => "trunc",
        Opcode::FRINTI => "nearbyint",
        Opcode::FRINTX => "rint",
        _ => return None,
    })
}

/// What an instruction with numbers in floating point computes from its operands alone.
pub fn computed(state: &State, instruction: &Instruction) -> Option<Value> {
    let (ops, opcode) = (&instruction.operands, instruction.opcode);
    if !matches!(ops[1], Operand::SIMDRegister(SIMDSizeCode::S | SIMDSizeCode::D, _)) {
        return match opcode {
            _ if super::vectors::computed(state, instruction).is_some() => super::vectors::computed(state, instruction),
            Opcode::FMOV => Some(moved(state, instruction)),
            // `movi d0, #0` and `movi v0.2d, #0` are how 0.0 comes into a register.
            Opcode::MOVI if is_zero(instruction) => Some(Value::constant("0.0")),
            _ => None,
        };
    }
    // C has a function of its own for a `float`.
    let suffix = if bits(&ops[1]) == 32 { "f" } else { "" };
    let a = value(state, &ops[1]);
    let of_two = |make: &dyn Fn(&str, &str) -> String| {
        let b = value(state, &ops[2]);
        let text = make(&a.text, &b.text);
        Value { text, reads: a.reads | b.reads, memory: a.memory || b.memory, once: a.once || b.once }
    };
    // C computes with a `float` in a variable of the other type as with a double.
    let single = |name: &str| state.types.declared_type(name).is_none_or(|ty| ty == "f32");
    let short = |text: &str| {
        if suffix == "f" && text == "0.0" {
            return "0.0f".to_owned();
        }
        let longer = suffix == "f" && !crate::float_alu::is_single(text, &single);
        if longer { format!("(f32){text}") } else { text.to_owned() }
    };
    let sum = |op: &str| of_two(&|a, b| format!("({} {op} {})", short(a), short(b)));
    let nearest = |name: &str| of_two(&|a, b| format!("{name}{suffix}({}, {})", trim(a), trim(b)));
    let of_one = |name: &str| format!("{name}{suffix}({})", trim(&a.text));
    Some(match opcode {
        Opcode::FMOV => return Some(moved(state, instruction)),
        Opcode::FADD => sum("+"),
        Opcode::FSUB => sum("-"),
        Opcode::FMUL => sum("*"),
        Opcode::FDIV => sum("/"),
        // They take the other number beside a NaN, as `fmin` and `fmax` of C do.
        Opcode::FMINNM => nearest("fmin"),
        Opcode::FMAXNM => nearest("fmax"),
        Opcode::FABD => of_two(&|a, b| format!("fabs{suffix}({a} - {b})")),
        Opcode::FNEG => Value { text: crate::brackets::negate(&a.text), ..a },
        Opcode::FABS => Value { text: of_one("fabs"), ..a },
        Opcode::FSQRT => Value { text: of_one("sqrt"), ..a },
        _ => {
            let rounded = of_one(rounding(opcode)?);
            let sign = if matches!(opcode, Opcode::FCVTMU | Opcode::FCVTPU | Opcode::FCVTAU | Opcode::FCVTNU) {
                "u"
            } else {
                "i"
            };
            let text = match ops[0] {
                Operand::SIMDRegister(..) if rounded_there(opcode) => rounded,
                Operand::SIMDRegister(..) => {
                    let width = bits(&ops[0]);
                    format!("f{width}_from_bits(({sign}{width}){rounded})")
                }
                Operand::Register(SizeCode::W, _) => format!("({sign}32){rounded}"),
                Operand::Register(..) => format!("({sign}64){rounded}"),
                _ => return None,
            };
            Value { text, ..a }
        }
    })
}

/// Whether `opcode` leaves a number in floating point.
const fn rounded_there(opcode: Opcode) -> bool {
    use Opcode as O;
    matches!(opcode, O::FRINTM | O::FRINTP | O::FRINTA | O::FRINTN | O::FRINTZ | O::FRINTI | O::FRINTX)
}

/// The number of the type `ty` in a stack slot that also holds integers.
pub fn from_slot(state: &State, slot: &Value, ty: &str) -> Option<Value> {
    let integer = ty.starts_with('f') && state.types.declared_type(&slot.text).is_some_and(|ty| ty.starts_with('u'));
    integer.then(|| Value { text: format!("{ty}_from_bits({})", slot.text), ..slot.clone() })
}

/// What a store of `text` as a `ty` puts into `target`: a slot that also holds integers takes the bits of a
/// number, and 16 bytes of zeros are no number.
pub fn stored(state: &State, target: &str, text: &str, ty: &str) -> String {
    let integer = state.types.declared_type(target).is_some_and(|ty| ty.starts_with('u'));
    match ty {
        "u128" if text == "0.0" => "0".to_owned(),
        "f32" | "f64" if integer => {
            inside(text, &format!("{ty}_from_bits")).map_or_else(|| format!("{ty}_bits({text})"), str::to_owned)
        }
        _ => text.to_owned(),
    }
}

/// The address `text` when it is a number, or the sum of a page and an offset.
pub fn fixed(text: &str) -> Option<u64> {
    trim(text).split(" + ").try_fold(0_u64, |sum, part| sum.checked_add(parse_number(part)?))
}

/// The number of the type `ty` that read-only data has at `address`.
pub fn literal(image: &Image, address: u64, ty: &str) -> Option<String> {
    if ty == "f32" {
        let bytes = read_only_bytes(image, address, 4)?.try_into().ok()?;
        return Some(float_literal(u32::from_le_bytes(bytes)));
    }
    let bytes = read_only_bytes(image, address, 8).filter(|_| ty == "f64")?.try_into().ok()?;
    Some(double_literal(u64::from_le_bytes(bytes)))
}
