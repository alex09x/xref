/*
 * XRef — AArch64 pseudo-C: one instruction's effect on the block (#347)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Data processing becomes expressions, loads and stores `*(T *)(address)` (a stack slot as a
//! local variable), calls `name(x0, …)` with the arguments the callee reads, and branches the
//! block's ending. The frame bookkeeping — saving and restoring the frame pointer, the link
//! register and the callee-saved registers, adjusting `sp` — and pointer authentication
//! (`paciasp`, `autiasp`, the hints) are dropped.

use yaxpeax_arm::armv8::a64::{Instruction, Opcode, Operand, SIMDSizeCode, ShiftStyle, SizeCode};

use super::access::{CLOBBERED, gpr, is_pair_load, is_store, simd};
use super::arith;
use super::compare::{Comparison, Guard, How, condition, depends, opposite};
use super::floats;
use super::signature::{Returned, Signature};
use super::state::{Change, State, Value, trim};

/// How a block ends after an instruction.
pub enum Flow {
    Next,
    Jump(u64),
    Cond {
        cond: String,
        /// The condition of the other way.
        neg: String,
        target: u64,
    },
    /// The statement that ends the function (`return x0;`, a tail call).
    Return(String),
}

/// What lifting an instruction needs besides the block state.
pub struct Context<'a> {
    /// What the address decoder made of the instruction.
    pub kind: super::super::decode::Kind,
    /// Whether the instruction saves or restores the frame (prologue or epilogue): dropped.
    pub bookkeeping: bool,
    /// Whether a call's result is read once right after it: it stays the call expression.
    pub fold_result: bool,
    pub pc: u64,
    /// The decoded address an `adr`, `adrp` or literal load names.
    pub address: Option<u64>,
    /// The stack pointer and frame pointer, as offsets from the stack pointer at entry.
    pub sp: Option<i64>,
    pub fp: Option<i64>,
    /// The conditions that the instructions behind this one read from the flags as it leaves them.
    pub flag_codes: u16,
    /// The registers live after the block.
    pub live_out: u64,
    /// The registers live after this instruction.
    pub live_after: u64,
    pub returned: Returned,
    /// Whether that value has 32 bits.
    pub returns_half: bool,
    /// What pseudo-C calls the function or import at a code address, and what it takes and gives back
    /// when its code is known.
    pub callee: &'a dyn Fn(u64) -> (String, Option<Signature>),
    /// A data address as pseudo-C names it: a string literal, a function, else the number.
    pub constant: &'a dyn Fn(u64) -> String,
    /// The number that read-only data has at an address, for a load of the type.
    pub literal: &'a dyn Fn(u64, &str) -> Option<String>,
    pub function: &'a std::ops::Range<u64>,
    pub text: &'a dyn Fn() -> String,
    /// How many argument registers a call takes when its callee is not known.
    pub passes: usize,
}

/// A register operand's number and whether it is the 64-bit or a SIMD one.
fn register(operand: &Operand) -> Option<usize> {
    match *operand {
        Operand::Register(_, n) | Operand::RegisterOrSP(_, n) | Operand::RegShift(_, _, _, n) if n < 31 => {
            Some(usize::from(n))
        }
        Operand::SIMDRegister(_, n) | Operand::SIMDRegisterElements(_, n, _) => Some(32 + usize::from(n)),
        _ => None,
    }
}

/// Whether an operand is the stack pointer (`RegisterOrSP` 31).
const fn is_sp(operand: &Operand) -> bool {
    matches!(operand, Operand::RegisterOrSP(_, 31))
}

/// Whether an operand is the zero register.
const fn is_zero(operand: &Operand) -> bool {
    matches!(operand, Operand::Register(_, 31))
}

/// The C type a load or store of this opcode and register moves.
pub(super) const fn memory_type(opcode: Opcode, operand: &Operand) -> &'static str {
    match opcode {
        Opcode::LDRB | Opcode::LDURB | Opcode::STRB | Opcode::STURB | Opcode::LDARB | Opcode::STLRB => "u8",
        Opcode::LDRH | Opcode::LDURH | Opcode::STRH | Opcode::STURH | Opcode::LDARH | Opcode::STLRH => "u16",
        Opcode::LDRSB | Opcode::LDURSB => "i8",
        Opcode::LDRSH | Opcode::LDURSH => "i16",
        Opcode::LDRSW | Opcode::LDURSW | Opcode::LDPSW => "i32",
        _ => match operand {
            Operand::Register(SizeCode::W, _) => "u32",
            Operand::SIMDRegister(SIMDSizeCode::D, _) => "f64",
            Operand::SIMDRegister(SIMDSizeCode::S, _) => "f32",
            Operand::SIMDRegister(SIMDSizeCode::H, _) => "u16",
            Operand::SIMDRegister(SIMDSizeCode::B, _) => "u8",
            Operand::SIMDRegister(_, _) => "u128",
            _ => "u64",
        },
    }
}

/// The width in bytes of a type `memory_type` names.
pub(super) fn width(ty: &str) -> i64 {
    match ty {
        "u8" | "i8" => 1,
        "u16" | "i16" => 2,
        "u32" | "i32" | "f32" => 4,
        "u128" => 16,
        _ => 8,
    }
}

/// `a op b` in parentheses.
pub(super) fn binary(a: &Value, op: &str, b: &Value) -> Value {
    Value {
        text: format!("({} {op} {})", a.text, b.text),
        reads: a.reads | b.reads,
        memory: a.memory || b.memory,
        once: a.once || b.once,
    }
}

fn hex(value: i64) -> String {
    // C takes `0x80000001` as an unsigned number of 32 bits, and so what a minus makes of it.
    let short = value.unsigned_abs() > u64::from(u32::MAX) || value.unsigned_abs() <= 0x7fff_ffff;
    if value < 0 && short { format!("-{:#x}", value.unsigned_abs()) } else { format!("{value:#x}") }
}

/// The value of an operand: a register, a shifted or extended register, an immediate.
pub fn value(state: &State, operand: &Operand) -> Value {
    match *operand {
        Operand::Register(_, 31) => Value::constant("0"),
        Operand::RegShift(style, amount, size, n) => {
            let base = if n == 31 { Value::constant("0") } else { state.read(usize::from(n)) };
            let shifted = |op: &str| {
                if amount == 0 {
                    return base.clone();
                }
                let shifted = binary(&base, op, &Value::constant(amount.to_string()));
                let bits = if size == SizeCode::W { 32 } else { 64 };
                Value { text: state.types.computed_in(&shifted.text, bits), ..shifted }
            };
            match style {
                ShiftStyle::LSL | ShiftStyle::UXTX | ShiftStyle::SXTX => shifted("<<"),
                ShiftStyle::LSR | ShiftStyle::ASR if amount == 0 => base,
                ShiftStyle::LSR | ShiftStyle::ASR => {
                    let bits = if size == SizeCode::W { 32 } else { 64 };
                    let text = state.types.moved_down(&base.text, style == ShiftStyle::ASR, bits, &amount.to_string());
                    binary(&Value { text, ..base }, ">>", &Value::constant(amount.to_string()))
                }
                ShiftStyle::ROR => {
                    arith::turned(state, (&base, &base), u32::from(amount), if size == SizeCode::W { 32 } else { 64 })
                }
                _ => arith::extended(&base, style, amount),
            }
        }
        Operand::Immediate(value) => Value::constant(number(u64::from(value))),
        Operand::Imm64(value) => Value::constant(number(value)),
        Operand::Imm16(value) => Value::constant(number(u64::from(value))),
        Operand::ImmShift(value, shift) => Value::constant(number(u64::from(value) << shift)),
        Operand::ImmediateDouble(value) => Value::constant(format!("{value:?}")),
        _ => register(operand).map_or_else(|| Value::constant("0"), |register| state.read(register)),
    }
}

/// The width of a register operand: 32 for `w0`.
pub(super) const fn bits(operand: &Operand) -> u8 {
    match operand {
        Operand::Register(SizeCode::W, _)
        | Operand::RegisterOrSP(SizeCode::W, _)
        | Operand::RegShift(_, _, SizeCode::W, _) => 32,
        _ => 64,
    }
}

/// The value of an operand for an instruction that takes it with or without a sign.
pub(super) fn signed_value(state: &State, operand: &Operand, signed: bool) -> Value {
    let value = value(state, operand);
    Value { text: state.types.as_number(&value.text, signed, bits(operand)), ..value }
}

/// The address a memory operand names, the base register's new value when it is written back,
/// and whether the address is a stack slot (named as a local).
fn address(state: &State, context: &Context<'_>, operand: &Operand, ty: &str) -> (Value, Option<(usize, Value)>) {
    let (base, offset, writeback, post) = match *operand {
        Operand::RegPreIndex(base, offset, writeback) => (base, i64::from(offset), writeback, false),
        Operand::RegPostIndex(base, offset) => (base, i64::from(offset), true, true),
        Operand::RegRegOffset(base, index, _, style, amount) => {
            let index = value(state, &Operand::RegShift(style, amount, SizeCode::X, index));
            let base = state.read(usize::from(base));
            return (binary(&base, "+", &index), None);
        }
        Operand::PCOffset(_) => {
            return (Value::constant(context.address.map_or_else(|| "pc".to_owned(), |at| format!("{at:#x}"))), None);
        }
        _ => return (Value::constant("?"), None),
    };
    let accessed = if post { 0 } else { offset };
    // A slot of the frame reads as a local.
    let frame = match base {
        31 => context.sp,
        29 => context.fp,
        _ => None,
    };
    let writeback = (writeback && base != 31 && base != 29).then(|| {
        let next = binary(&state.read(usize::from(base)), "+", &Value::constant(hex(offset)));
        (usize::from(base), next)
    });
    if let Some(frame) = frame {
        let at = frame + accessed;
        let name = if at < 0 { format!("local_{:x}", at.unsigned_abs()) } else { format!("stack_{at:x}") };
        return (Value::constant(format!("&{name}")), writeback);
    }
    let base = state.read(usize::from(base));
    let text = if accessed == 0 { base.text.clone() } else { format!("({} + {})", base.text, hex(accessed)) };
    let _ = ty;
    (Value { text, ..base }, writeback)
}

/// `*(T *)(address)`, or the local a frame address names.
fn deref(address: &Value, ty: &str) -> Value {
    if let Some(local) = address.text.strip_prefix('&') {
        return Value::constant(local.to_owned());
    }
    Value { text: format!("*({ty} *){}", wrap(&address.text)), reads: address.reads, memory: true, once: address.once }
}

/// What a load of the type `ty` gets from `address`. A slot has a type of its own, without a sign (#532).
fn loaded(state: &State, address: &Value, ty: &str) -> Value {
    let value = deref(address, ty);
    if let Some(number) = floats::from_slot(state, &value, ty) {
        return number;
    }
    if let Some(names) = halves(state, &value.text, ty) {
        return Value { text: crate::wide_slots::joined(&state.types, names), ..value };
    }
    let slot = state.types.declared_bits(&value.text);
    let bits = u8::try_from(width(ty) * 8).unwrap_or(64);
    let whole = ty.starts_with(['f', 'u']) && slot.is_none_or(|slot| slot <= bits || bits >= 64);
    if value.text.starts_with('*') || whole {
        return value;
    }
    Value { text: crate::c_types::cast(&value.text, &ty[..1], bits), ..value }
}

/// The two slots that a move of 16 bytes (`ty`) to or from the slot `name` takes, when they are apart.
fn halves(state: &State, name: &str, ty: &str) -> Option<[String; 2]> {
    let whole = state.types.declared_type(name).is_none_or(|declared| declared == "u128");
    let address = Value::constant(format!("&{name}"));
    (ty == "u128" && !whole).then(|| [name.to_owned(), offset(&address, 8).text[1..].to_owned()])
}

/// An address in parentheses unless it is one name or number.
fn wrap(text: &str) -> String {
    if text.starts_with('(') || text.chars().all(|c| c.is_alphanumeric() || c == '_') {
        text.to_owned()
    } else {
        format!("({text})")
    }
}

/// Whether a load or store only saves or restores the frame: callee-saved registers, the frame
/// pointer or the link register, at a frame address.
pub fn frame_bookkeeping(instruction: &Instruction) -> bool {
    let saved = |operand: &Operand| match *operand {
        Operand::Register(SizeCode::X, n) => (19..=30).contains(&n),
        Operand::SIMDRegister(SIMDSizeCode::D, n) => (8..=15).contains(&n),
        _ => false,
    };
    let frame = instruction
        .operands
        .iter()
        .any(|operand| matches!(*operand, Operand::RegPreIndex(31 | 29, _, _) | Operand::RegPostIndex(31 | 29, _)));
    let pair = matches!(instruction.opcode, Opcode::STP | Opcode::LDP);
    frame && saved(&instruction.operands[0]) && (!pair || saved(&instruction.operands[1]))
}

/// Lift one instruction into the block's state; how the block goes on.
#[allow(clippy::too_many_lines)] // One arm per family of A64 instructions.
pub fn lift(state: &mut State, instruction: &Instruction, context: &Context<'_>) -> Flow {
    let ops = &instruction.operands;
    let opcode = instruction.opcode;
    let dest = register(&ops[0]);
    let set = |state: &mut State, value: Value| {
        if let Some(register) = dest {
            let value = arith::held(state, instruction, value);
            state.write(register, value);
        }
    };
    let computed = |state: &State, value: Value| arith::computed(state, &ops[0], value);
    // Any other flag-setting instruction ends a conditional compare's guard.
    if matches!(opcode, Opcode::SUBS | Opcode::ADDS | Opcode::ANDS | Opcode::FCMP | Opcode::FCMPE) {
        state.guard = None;
    }
    let mnemonic = (context.text)();
    // Pointer authentication signs and checks pointers; the pseudo-C drops it.
    if ["pac", "aut", "xpac"].iter().any(|prefix| mnemonic.starts_with(prefix)) {
        return Flow::Next;
    }
    match context.kind {
        // The authenticated returns and calls and jumps through a register.
        super::super::decode::Kind::Return if opcode != Opcode::RET => {
            return returned(state, context);
        }
        super::super::decode::Kind::IndirectCall(register) if opcode != Opcode::BLR => {
            let target = state.read(usize::from(register));
            return call_through(state, context, &target);
        }
        _ => {}
    }
    // A return the address decoder does not know (`retabsppc`).
    if mnemonic.starts_with("reta") {
        return returned(state, context);
    }
    if mnemonic.starts_with("udf") || matches!(opcode, Opcode::BRK | Opcode::HLT) {
        return Flow::Return("__builtin_trap();".to_owned());
    }
    match opcode {
        Opcode::HINT | Opcode::DMB(_) | Opcode::DSB(_) | Opcode::ISB | Opcode::CLREX => {}
        // The frame: `sp` adjustments and setting the frame pointer.
        Opcode::ADD | Opcode::SUB if is_sp(&ops[0]) || (dest == Some(29) && is_sp(&ops[1])) => {}
        _ if context.bookkeeping => {}
        Opcode::ADR | Opcode::ADRP => {
            // `adrp` has a page, and `adr` what stands there.
            let name = |at: u64| if opcode == Opcode::ADR { (context.constant)(at) } else { format!("{at:#x}") };
            set(state, Value::constant(context.address.map_or_else(|| "0".to_owned(), name)));
        }
        // An address in the frame: a local's.
        Opcode::ADD | Opcode::SUB
            if is_sp(&ops[1]) || matches!(ops[1], Operand::Register(_, 29) | Operand::RegisterOrSP(_, 29)) =>
        {
            let base = if is_sp(&ops[1]) { context.sp } else { context.fp };
            let step = parse_number(&value(state, &ops[2]).text).and_then(|n| i64::try_from(n).ok());
            if let (Some(base), Some(step)) = (base, step) {
                let at = if opcode == Opcode::ADD { base + step } else { base - step };
                let name = if at < 0 { format!("&local_{:x}", at.unsigned_abs()) } else { format!("&stack_{at:x}") };
                set(state, Value::constant(name));
            }
        }
        Opcode::ADD | Opcode::SUB => {
            let (a, b) = (value(state, &ops[1]), arith::second(state, instruction));
            // `adrp` and `add` name one address.
            if opcode == Opcode::ADD
                && let (Some(page), Some(offset)) = (parse_number(&a.text), parse_number(&b.text))
            {
                set(state, Value::constant((context.constant)(page.wrapping_add(offset))));
            } else if b.text == "0" {
                set(state, a);
            } else {
                let sum = computed(state, binary(&a, if opcode == Opcode::ADD { "+" } else { "-" }, &b));
                set(state, sum);
            }
        }
        Opcode::SUBS | Opcode::ADDS | Opcode::ANDS | Opcode::BICS => {
            let (a, b) = (value(state, &ops[1]), arith::second(state, instruction));
            let b = if opcode == Opcode::BICS { arith::inverted(state, &ops[1], &b) } else { b };
            let (how, op) = match opcode {
                Opcode::SUBS => (How::Difference, "-"),
                Opcode::ADDS => (How::Sum, "+"),
                _ => (How::Bits, "&"),
            };
            state.flags = Some(Comparison::new(a.clone(), b.clone(), how, bits(&ops[1])));
            state.guard = None;
            if !is_zero(&ops[0]) {
                let result = computed(state, binary(&a, op, &b));
                set(state, result);
                if let Some(flags) = &mut state.flags {
                    flags.result = dest;
                }
            }
        }
        Opcode::AND | Opcode::ORR | Opcode::EOR | Opcode::BIC | Opcode::ORN | Opcode::EON => {
            let (a, b) = (value(state, &ops[1]), value(state, &ops[2]));
            let not = || arith::inverted(state, &ops[0], &b);
            if let (Some(a), Some(b)) = (parse_number(&a.text), parse_number(&b.text)) {
                let known = match opcode {
                    Opcode::ORR => Some(a | b),
                    Opcode::AND => Some(a & b),
                    Opcode::EOR => Some(a ^ b),
                    _ => None,
                };
                if let Some(known) = known {
                    set(state, Value::constant(number(known)));
                    return Flow::Next;
                }
            }
            let result = match opcode {
                // `mov` is `orr` with the zero register, and `mvn` is `orn` with it.
                Opcode::ORR if a.text == "0" => return moved(state, instruction, dest, b),
                Opcode::ORN if a.text == "0" => not(),
                Opcode::ORR => binary(&a, "|", &b),
                Opcode::AND => binary(&a, "&", &b),
                Opcode::EOR => binary(&a, "^", &b),
                Opcode::BIC => binary(&a, "&", &not()),
                Opcode::ORN => binary(&a, "|", &not()),
                _ => binary(&a, "^", &not()),
            };
            let result = computed(state, result);
            set(state, result);
        }
        Opcode::MOVN => {
            let v = value(state, &ops[1]);
            let inverse = |n: u64| match bits(&ops[0]) {
                32 if n >> 31 == 1 => hex((!n & 0xffff_ffff).cast_signed()),
                _ => hex((!n).cast_signed()),
            };
            let text = parse_number(&v.text).map_or_else(|| format!("~{}", v.text), inverse);
            set(state, Value::constant(text));
        }
        Opcode::MOVK => {
            let (old, part) = (dest.map(|register| state.read(register)), value(state, &ops[1]));
            let (Operand::ImmShift(_, shift), Some(old)) = (ops[1], old) else { return Flow::Next };
            let merged = match (parse_number(&old.text), parse_number(&part.text)) {
                (Some(old), Some(part)) => Value::constant(format!("{:#x}", (old & !(0xffff_u64 << shift)) | part)),
                _ => binary(&binary(&old, "&", &Value::constant(format!("{:#x}", !(0xffff_u64 << shift)))), "|", &part),
            };
            set(state, merged);
        }
        Opcode::MADD | Opcode::MSUB => {
            let product = computed(state, binary(&value(state, &ops[1]), "*", &value(state, &ops[2])));
            let addend = value(state, &ops[3]);
            let result = computed(state, arith::accumulated(&addend, opcode == Opcode::MSUB, &product));
            set(state, result);
        }
        Opcode::SMADDL | Opcode::UMADDL | Opcode::SMSUBL | Opcode::UMSUBL => {
            let product = arith::long_product(state, instruction);
            set(state, product);
        }
        // A scalar widening multiply (`smull x0, w1, w2`).
        Opcode::SMULL | Opcode::UMULL if matches!(ops[1], Operand::Register(..)) => {
            let product = arith::long_product(state, instruction);
            set(state, product);
        }
        // A conditional compare: compares under the condition, else sets the flags it names.
        Opcode::CCMP | Opcode::CCMN => {
            let (Operand::Immediate(nzcv), Operand::ConditionCode(code)) = (ops[2], ops[3]) else { return Flow::Next };
            let (holds, fails) = (condition(state, code), opposite(state, code));
            let on = depends(state);
            state.guard_reads = (on.reads, on.memory, on.once);
            let (a, b) = (value(state, &ops[0]), value(state, &ops[1]));
            let how = if opcode == Opcode::CCMP { How::Difference } else { How::Sum };
            state.flags = Some(Comparison::new(a, b, how, bits(&ops[0])));
            state.guard = Some(Guard { holds, fails, nzcv: u8::try_from(nzcv & 0xf).unwrap_or(0) });
            return Flow::Next;
        }
        Opcode::SDIV | Opcode::UDIV => {
            let number = |operand: &Operand| signed_value(state, operand, opcode == Opcode::SDIV);
            let quotient = binary(&number(&ops[1]), "/", &number(&ops[2]));
            set(state, quotient);
        }
        Opcode::LSLV => {
            let shifted = computed(state, binary(&value(state, &ops[1]), "<<", &value(state, &ops[2])));
            set(state, shifted);
        }
        Opcode::LSRV | Opcode::ASRV => {
            let (of, by) = (value(state, &ops[1]), value(state, &ops[2]));
            let text = state.types.moved_down(&of.text, opcode == Opcode::ASRV, bits(&ops[0]), &by.text);
            set(state, binary(&Value { text, ..of }, ">>", &by));
        }
        Opcode::SMULH | Opcode::UMULH => {
            let product = arith::high_product(state, instruction);
            set(state, product);
        }
        Opcode::EXTR => {
            let Operand::Immediate(places) = ops[3] else { return unknown(state, context, dest) };
            let (above, low) = (value(state, &ops[1]), value(state, &ops[2]));
            let turned = arith::turned(state, (&above, &low), places, u32::from(bits(&ops[0])));
            set(state, turned);
        }
        Opcode::UBFM | Opcode::SBFM | Opcode::BFM => {
            let (Operand::Immediate(rotate), Operand::Immediate(top)) = (ops[2], ops[3]) else { return Flow::Next };
            let field = if opcode == Opcode::BFM { arith::inserted } else { arith::bitfield };
            let field = field(state, instruction, rotate, top);
            set(state, field);
        }
        Opcode::CSEL | Opcode::CSINC | Opcode::CSINV | Opcode::CSNEG => {
            let Operand::ConditionCode(code) = ops[3] else { return Flow::Next };
            let (cond, other_way) = (condition(state, code), opposite(state, code));
            state.flag_codes = context.flag_codes;
            let (a, b) = (value(state, &ops[1]), value(state, &ops[2]));
            let other = match opcode {
                Opcode::CSEL => b.text.clone(),
                Opcode::CSINC if b.text == "0" => "1".to_owned(),
                Opcode::CSINC if b.text == "1" => "2".to_owned(),
                Opcode::CSINC => computed(state, Value::constant(format!("({} + 1)", b.text))).text,
                Opcode::CSINV => arith::inverted(state, &ops[0], &b).text,
                _ => computed(state, Value::constant(crate::brackets::negate(&b.text))).text,
            };
            let (one, other) = state.types.arms(&a.text, &other, u32::from(bits(&ops[0])));
            let text = match (one.as_str(), other.as_str()) {
                ("0", "1") => format!("({})", trim(&other_way)),
                _ => format!("({cond} ? {one} : {other})"),
            };
            let on = depends(state);
            let (reads, memory) = (on.reads | a.reads | b.reads, on.memory || a.memory || b.memory);
            set(state, Value { text, reads, memory, once: on.once });
        }
        Opcode::CLZ | Opcode::RBIT | Opcode::REV | Opcode::REV16 if dest.is_some_and(|register| register < 32) => {
            let turned = arith::turned_around(state, instruction);
            set(state, turned);
        }
        Opcode::RORV => {
            let turned = arith::turned_by(state, instruction);
            set(state, turned);
        }
        Opcode::ADC | Opcode::SBC => {
            if state.flags.is_none() {
                return unknown(state, context, dest);
            }
            let sum = arith::with_carry(state, instruction);
            state.flag_codes = context.flag_codes;
            set(state, sum);
        }
        Opcode::MOVZ => set(state, value(state, &ops[1])),
        Opcode::FCCMP | Opcode::FCCMPE => {
            let (Operand::Immediate(nzcv), Operand::ConditionCode(code)) = (ops[2], ops[3]) else { return Flow::Next };
            let (holds, fails, on) = (condition(state, code), opposite(state, code), depends(state));
            let (a, b) = (value(state, &ops[0]), value(state, &ops[1]));
            state.guard_reads = (on.reads, on.memory, on.once);
            state.flags = Some(Comparison::new(a, b, How::Float, floats::bits(&ops[0])));
            state.guard = Some(Guard { holds, fails, nzcv: u8::try_from(nzcv & 0xf).unwrap_or(0) });
        }
        Opcode::SCVTF | Opcode::UCVTF | Opcode::FCVTZS | Opcode::FCVTZU | Opcode::FCVT => {
            let converted = arith::converted(state, instruction);
            set(state, converted);
        }
        Opcode::FCSEL => {
            let Operand::ConditionCode(code) = ops[3] else { return unknown(state, context, dest) };
            let cond = condition(state, code);
            state.flag_codes = context.flag_codes;
            let (a, b) = (value(state, &ops[1]), value(state, &ops[2]));
            let on = depends(state);
            let text = format!("({cond} ? {} : {})", a.text, b.text);
            let (reads, memory) = (on.reads | a.reads | b.reads, on.memory || a.memory || b.memory);
            set(state, Value { text, reads, memory, once: on.once });
        }
        Opcode::FMADD | Opcode::FMSUB | Opcode::FNMADD | Opcode::FNMSUB | Opcode::FNMUL => {
            let sum = arith::fused(state, instruction);
            set(state, sum);
        }
        Opcode::FCMP | Opcode::FCMPE => {
            let (a, b) = (value(state, &ops[0]), value(state, &ops[1]));
            state.flags = Some(Comparison::new(a, b, How::Float, floats::bits(&ops[0])));
            state.guard = None;
        }
        _ if is_store(opcode) => store(state, instruction, context),
        _ if is_load(opcode) => load(state, instruction, context),
        Opcode::BL | Opcode::BLR => return call(state, context, instruction, false),
        Opcode::B => {
            let Some(target) = context.address.or_else(|| branch_target(instruction, context.pc)) else {
                return Flow::Next;
            };
            if context.function.contains(&target) {
                return Flow::Jump(target);
            }
            return call(state, context, instruction, true);
        }
        Opcode::BR => {
            let target = value(state, &ops[0]);
            return Flow::Return(format!("goto *{};", target.text));
        }
        Opcode::Bcc(code) => {
            let Some(target) = branch_target(instruction, context.pc) else { return Flow::Next };
            // The values that the block hands on are set in front of the branch.
            state.finish(context.live_out, 0);
            return Flow::Cond { cond: condition(state, code), neg: opposite(state, code), target };
        }
        Opcode::CBZ | Opcode::CBNZ => {
            let Some(target) = branch_target(instruction, context.pc) else { return Flow::Next };
            state.finish(context.live_out, register(&ops[0]).map_or(0, |tested| 1 << tested));
            let v = arith::exact(state, value(state, &ops[0]), bits(&ops[0]));
            let (op, other) = if opcode == Opcode::CBZ { ("==", "!=") } else { ("!=", "==") };
            let test = |op: &str| format!("{} {op} 0", v.text);
            return Flow::Cond { cond: test(op), neg: test(other), target };
        }
        Opcode::TBZ | Opcode::TBNZ => {
            let (Operand::Imm16(bit) | Operand::ImmShift(bit, _)) = ops[1] else { return Flow::Next };
            let Some(target) = branch_target(instruction, context.pc) else { return Flow::Next };
            state.finish(context.live_out, register(&ops[0]).map_or(0, |tested| 1 << tested));
            let v = value(state, &ops[0]);
            let (op, other) = if opcode == Opcode::TBZ { ("==", "!=") } else { ("!=", "==") };
            let test = |op: &str| format!("({} & {:#x}) {op} 0", v.text, 1_u64 << bit);
            return Flow::Cond { cond: test(op), neg: test(other), target };
        }
        Opcode::RET => return returned(state, context),
        _ => match floats::computed(state, instruction) {
            Some(number) => set(state, number),
            None => return unknown(state, context, dest),
        },
    }
    Flow::Next
}

/// The end of the function with what it returns. The type of the function cuts the value itself.
fn returned(state: &State, context: &Context<'_>) -> Flow {
    match context.returned {
        Returned::Nothing => return Flow::Return("return;".to_owned()),
        Returned::Float(_) => return Flow::Return(format!("return {};", trim(&state.read(32).text))),
        Returned::Integer => {}
    }
    let value = state.read(0).text;
    let below = parse_number(&value).and_then(|number| u32::try_from(number).ok()).map(u32::cast_signed);
    let text = match below.filter(|number| context.returns_half && (-0x1000..0).contains(number)) {
        Some(number) => hex(number.into()),
        None if context.returns_half => trim(crate::c_types::stored(&value, 32)).to_owned(),
        None => trim(&value).to_owned(),
    };
    Flow::Return(format!("return {text};"))
}

/// An instruction without pseudo-C of its own stays as a comment, and its result has its name.
fn unknown(state: &mut State, context: &Context<'_>, dest: Option<usize>) -> Flow {
    let text = (context.text)();
    state.emit(format!("/* {text} */"));
    if let Some(register) = dest {
        state.write(register, Value::constant(format!("__{}", text.split(' ').next().unwrap_or("op"))));
    }
    Flow::Next
}

const fn is_load(opcode: Opcode) -> bool {
    matches!(
        opcode,
        Opcode::LDR
            | Opcode::LDRB
            | Opcode::LDRH
            | Opcode::LDRSB
            | Opcode::LDRSH
            | Opcode::LDRSW
            | Opcode::LDUR
            | Opcode::LDURB
            | Opcode::LDURH
            | Opcode::LDURSB
            | Opcode::LDURSH
            | Opcode::LDURSW
            | Opcode::LDAR
            | Opcode::LDARB
            | Opcode::LDARH
            | Opcode::LDAXR
            | Opcode::LDXR
            | Opcode::LDTR
    ) || is_pair_load(opcode)
}

/// A number written as `0x…` or in decimal.
pub(super) fn parse_number(text: &str) -> Option<u64> {
    text.strip_prefix("0x").map_or_else(|| text.parse().ok(), |hex| u64::from_str_radix(hex, 16).ok())
}

/// The target of a direct branch.
fn branch_target(instruction: &Instruction, pc: u64) -> Option<u64> {
    instruction.operands.iter().find_map(|operand| match *operand {
        Operand::PCOffset(offset) => Some(pc.wrapping_add_signed(offset)),
        _ => None,
    })
}

/// `mov`: the register `dest` gets `value`.
fn moved(state: &mut State, instruction: &Instruction, dest: Option<usize>, value: Value) -> Flow {
    if let Some(register) = dest {
        let value = arith::held(state, instruction, value);
        state.write(register, value);
    }
    Flow::Next
}

/// A store: `*(T *)(address) = value;`, a pair as two.
fn store(state: &mut State, instruction: &Instruction, context: &Context<'_>) {
    let ops = &instruction.operands;
    let pair = matches!(instruction.opcode, Opcode::STP | Opcode::STNP);
    let memory = if pair { &ops[2] } else { &ops[1] };
    let ty = memory_type(instruction.opcode, &ops[0]);
    let (address, writeback) = address(state, context, memory, ty);
    let read = |state: &State| -> Vec<Value> {
        ops.iter().take(if pair { 2 } else { 1 }).map(|operand| value(state, operand)).collect()
    };
    let targets = |address: &Value| {
        let mut targets = vec![deref(address, ty).text];
        if pair {
            targets.push(deref(&offset(address, width(ty)), ty).text);
        }
        targets
    };
    let locals: Vec<String> = targets(&address).into_iter().filter(|target| !target.starts_with('*')).collect();
    let mut address = [address];
    for change in std::iter::once(Change::Memory).chain(locals.iter().map(|local| Change::Slot(local))) {
        state.before_memory_change(change, &mut address);
    }
    // What the values were read from has its own statements now.
    let (values, targets) = (read(state), targets(&address[0]));
    for (target, stored) in targets.iter().zip(&values) {
        let stored = floats::stored(state, target, trim(&stored.text), ty);
        if let Some(names) = halves(state, target, ty) {
            let halves = crate::wide_slots::halves(&stored, &|offset| format!("{offset:#x}"));
            for line in crate::wide_slots::stored(&state.types, &names, &halves) {
                state.emit(line);
            }
            continue;
        }
        match crate::wide_slots::store_pair(target, &stored, &|offset| format!("{offset:#x}")) {
            Some(both) => both.into_iter().for_each(|line| state.emit(line)),
            None => state.emit(format!("{target} = {stored};")),
        }
    }
    if let Some((base, next)) = writeback {
        state.write(base, next);
    }
}

/// An address `bytes` further on.
fn offset(address: &Value, bytes: i64) -> Value {
    let slot = [("&local_", -1), ("&stack_", 1)]
        .into_iter()
        .find_map(|(start, sign)| i64::from_str_radix(address.text.strip_prefix(start)?, 16).ok().map(|at| sign * at));
    if let Some(next) = slot.map(|at| at + bytes) {
        let start = if next < 0 { "local" } else { "stack" };
        return Value::constant(format!("&{start}_{:x}", next.unsigned_abs()));
    }
    Value { text: format!("({} + {})", address.text, hex(bytes)), ..address.clone() }
}

/// A load, a pair loading two registers.
fn load(state: &mut State, instruction: &Instruction, context: &Context<'_>) {
    let ops = &instruction.operands;
    let pair = is_pair_load(instruction.opcode);
    let memory = if pair { &ops[2] } else { &ops[1] };
    let ty = memory_type(instruction.opcode, &ops[0]);
    let (address, writeback) = address(state, context, memory, ty);
    let get = |address: &Value| {
        let fixed = ty.starts_with('f').then(|| floats::fixed(&address.text)).flatten();
        let literal = fixed.and_then(|at| (context.literal)(at, ty));
        literal.map_or_else(|| loaded(state, address, ty), Value::constant)
    };
    let loaded = get(&address);
    let second = pair.then(|| get(&offset(&address, width(ty))));
    // `ldrsh w8` leaves zeros above the 32 bits.
    let short = matches!(instruction.opcode, Opcode::LDRSB | Opcode::LDRSH | Opcode::LDURSB | Opcode::LDURSH);
    let loaded = if short { arith::held(state, instruction, loaded) } else { loaded };
    if let Some(register) = register(&ops[0]) {
        state.write(register, loaded);
    }
    if let (Some(second), Some(register)) = (second, register(&ops[1])) {
        state.write(register, second);
    }
    if let Some((base, next)) = writeback {
        state.write(base, next);
    }
}

/// The text of a call of `name` with the arguments in the first `integers` of `x0` to `x7` and `floats` of
/// `d0` to `d7`. The values of the registers the call changes die
/// with it (the ones it takes are in its arguments); the values that read those registers, or memory, become
/// statements first. The callee reads all of the registers `whole`.
fn called(state: &mut State, name: &str, (integers, floats): (usize, usize), whole: super::Regs) -> Value {
    let registers = (0..integers).chain((0..floats).map(|register| 32 + register));
    let mut arguments: Vec<Value> = registers.map(|register| state.read(register)).collect();
    for (register, value) in arguments.iter_mut().enumerate().take(integers) {
        // The variable of `w1` has zeros above it in the register: with a sign there is a cast in the text.
        let short = || state.types.declared_bits(&format!("x{register}")).is_some_and(|bits| bits <= 32);
        let signed =
            |text: &str| state.types.declared_type(text) == Some("i32") || short() && state.types.is_negative(text);
        if whole & 1 << register != 0 && signed(trim(&value.text)) {
            value.text = crate::c_types::cast(trim(&value.text), "u", 32);
        }
    }
    state.clobber(CLOBBERED);
    state.before_write(CLOBBERED, &mut arguments);
    state.before_memory_change(Change::Call, &mut arguments);
    // The call can stand in an expression behind this line, where its arguments still have to be the same.
    let reads = arguments.iter().fold(0, |set, value| set | value.reads);
    let arguments: Vec<&str> = arguments.iter().map(|value| trim(&value.text)).collect();
    Value { text: format!("{name}({})", arguments.join(", ")), reads, memory: true, once: true }
}

/// A call through a register holding `target` (an authenticated `blraa`).
fn call_through(state: &mut State, context: &Context<'_>, target: &Value) -> Flow {
    let name = wrap(trim(&target.text));
    let call = called(state, &name, (context.passes, 0), 0);
    keep_result(state, context, &call.text, None);
    Flow::Next
}

/// A call (`bl`, `blr`) or a tail call (`b` out of the function): its arguments are the argument
/// registers the callee reads; its result is `x0` when the code after it reads `x0`.
fn call(state: &mut State, context: &Context<'_>, instruction: &Instruction, tail: bool) -> Flow {
    let (name, known) = match instruction.opcode {
        // A call through a register calls the pointer it holds.
        Opcode::BLR => (wrap(trim(&value(state, &instruction.operands[0]).text)), None),
        _ => branch_target(instruction, context.pc)
            .map_or_else(|| ("fn_unknown".to_owned(), Some(Signature::default())), |target| (context.callee)(target)),
    };
    let call = called(
        state,
        &name,
        known.map_or((context.passes, 0), |known| (known.integers, known.floats)),
        known.map_or(0, |known| known.whole),
    );
    let text = &call.text;
    if tail {
        let gives = context.returned != Returned::Nothing;
        return Flow::Return(if gives { format!("return {text};") } else { format!("{text};") });
    }
    if context.fold_result {
        let register = result_register(context, known);
        state.write(register, call);
    } else {
        keep_result(state, context, text, known);
    }
    Flow::Next
}

/// The register that a call of a function with the signature `known` has its result in.
fn result_register(context: &Context<'_>, known: Option<Signature>) -> usize {
    match known.map(|known| known.returned) {
        Some(Returned::Float(_)) => 32,
        // Only one of the two is read behind a call of unknown code.
        None if context.live_after & gpr(0) == 0 && context.live_after & simd(0) != 0 => 32,
        _ => 0,
    }
}

/// The call `text` as a statement, with its result in a variable when the code behind it reads one.
fn keep_result(state: &mut State, context: &Context<'_>, text: &str, known: Option<Signature>) {
    let register = result_register(context, known);
    if context.live_after & (1 << register) == 0 {
        return state.emit(format!("{text};"));
    }
    let statement = format!("{} = {text};", state.target(register));
    state.emit(statement);
    state.assigned(register);
}

/// A constant as the x86-64 pseudo-C writes one: small values in decimal, the rest in hex.
pub fn number(value: u64) -> String {
    if value < 10 { value.to_string() } else { format!("{value:#x}") }
}
