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
use super::compare::{Comparison, How, condition, depends, opposite};
use super::state::{Change, State, Value, trim};
use crate::idents::has_ident;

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
    /// Whether the function returns a value in `x0` (or `d0`).
    pub returns: bool,
    /// What pseudo-C calls the function or import at a code address, and how many integer
    /// arguments it reads.
    pub callee: &'a dyn Fn(u64) -> (String, usize),
    /// A data address as pseudo-C names it: a string literal, a function, else the number.
    pub constant: &'a dyn Fn(u64) -> String,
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
fn binary(a: &Value, op: &str, b: &Value) -> Value {
    Value {
        text: format!("({} {op} {})", a.text, b.text),
        reads: a.reads | b.reads,
        memory: a.memory || b.memory,
        once: false,
    }
}

fn hex(value: i64) -> String {
    if value < 0 { format!("-{:#x}", value.unsigned_abs()) } else { format!("{value:#x}") }
}

/// The value of an operand: a register, a shifted or extended register, an immediate.
pub fn value(state: &State, operand: &Operand) -> Value {
    match *operand {
        Operand::Register(_, 31) => Value::constant("0"),
        Operand::RegShift(style, amount, size, n) => {
            let base = if n == 31 { Value::constant("0") } else { state.read(usize::from(n)) };
            let shifted = |op: &str| {
                if amount == 0 { base.clone() } else { binary(&base, op, &Value::constant(amount.to_string())) }
            };
            match style {
                ShiftStyle::LSL | ShiftStyle::UXTX | ShiftStyle::SXTX => shifted("<<"),
                ShiftStyle::LSR | ShiftStyle::ASR if amount == 0 => base,
                ShiftStyle::LSR | ShiftStyle::ASR => {
                    let bits = if size == SizeCode::W { 32 } else { 64 };
                    let text = state.types.as_number(&base.text, style == ShiftStyle::ASR, bits);
                    binary(&Value { text, ..base }, ">>", &Value::constant(amount.to_string()))
                }
                ShiftStyle::ROR => Value { text: format!("__ror({}, {amount})", base.text), ..base },
                ShiftStyle::UXTB => Value { text: format!("(u8){}", base.text), ..base },
                ShiftStyle::UXTH => Value { text: format!("(u16){}", base.text), ..base },
                ShiftStyle::UXTW => Value { text: format!("(u32){}", base.text), ..base },
                ShiftStyle::SXTB => Value { text: format!("(i8){}", base.text), ..base },
                ShiftStyle::SXTH => Value { text: format!("(i16){}", base.text), ..base },
                ShiftStyle::SXTW => Value { text: format!("(i32){}", base.text), ..base },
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
const fn bits(operand: &Operand) -> u8 {
    match operand {
        Operand::Register(SizeCode::W, _)
        | Operand::RegisterOrSP(SizeCode::W, _)
        | Operand::RegShift(_, _, SizeCode::W, _) => 32,
        _ => 64,
    }
}

/// The value of an operand for an instruction that takes it with or without a sign.
fn signed_value(state: &State, operand: &Operand, signed: bool) -> Value {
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
    Value { text: format!("*({ty} *){}", wrap(&address.text)), reads: address.reads, memory: true, once: false }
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
            state.write(register, value);
        }
    };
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
            let value = context.returns.then(|| state.read(0));
            return Flow::Return(value.map_or_else(|| "return;".to_owned(), |v| format!("return {};", trim(&v.text))));
        }
        super::super::decode::Kind::IndirectCall(register) if opcode != Opcode::BLR => {
            let target = state.read(usize::from(register));
            return call_through(state, context, &target);
        }
        _ => {}
    }
    // A return the address decoder does not know (`retabsppc`).
    if mnemonic.starts_with("reta") {
        let value = context.returns.then(|| state.read(0));
        return Flow::Return(value.map_or_else(|| "return;".to_owned(), |v| format!("return {};", trim(&v.text))));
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
            set(state, Value::constant(context.address.map_or_else(|| "0".to_owned(), |at| format!("{at:#x}"))));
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
            let (a, b) = (value(state, &ops[1]), value(state, &ops[2]));
            // `adrp` and `add` name one address.
            if opcode == Opcode::ADD
                && let (Some(page), Some(offset)) = (parse_number(&a.text), parse_number(&b.text))
            {
                set(state, Value::constant((context.constant)(page.wrapping_add(offset))));
            } else if b.text == "0" {
                set(state, a);
            } else {
                set(state, binary(&a, if opcode == Opcode::ADD { "+" } else { "-" }, &b));
            }
        }
        Opcode::SUBS | Opcode::ADDS | Opcode::ANDS => {
            let (a, b) = (value(state, &ops[1]), value(state, &ops[2]));
            let (how, op) = match opcode {
                Opcode::SUBS => (How::Difference, "-"),
                Opcode::ADDS => (How::Sum, "+"),
                _ => (How::Bits, "&"),
            };
            state.flags = Some(Comparison::new(a.clone(), b.clone(), how, bits(&ops[1])));
            state.guard = None;
            if !is_zero(&ops[0]) {
                set(state, binary(&a, op, &b));
                if let Some(flags) = &mut state.flags {
                    flags.result = dest;
                }
            }
        }
        Opcode::AND | Opcode::ORR | Opcode::EOR | Opcode::BIC | Opcode::ORN | Opcode::EON => {
            let (a, b) = (value(state, &ops[1]), value(state, &ops[2]));
            let result = match opcode {
                // `mov` is `orr` with the zero register.
                Opcode::ORR if a.text == "0" => b,
                Opcode::ORR => binary(&a, "|", &b),
                Opcode::AND => binary(&a, "&", &b),
                Opcode::EOR => binary(&a, "^", &b),
                Opcode::BIC => binary(&a, "& ~", &b),
                Opcode::ORN => binary(&a, "| ~", &b),
                _ => binary(&a, "^ ~", &b),
            };
            set(state, result);
        }
        Opcode::MOVN => {
            let v = value(state, &ops[1]);
            let text = parse_number(&v.text).map_or_else(|| format!("~{}", v.text), |n| hex(!(n.cast_signed())));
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
            let product = binary(&value(state, &ops[1]), "*", &value(state, &ops[2]));
            let addend = value(state, &ops[3]);
            let result = match (opcode, addend.text.as_str()) {
                (_, "0") => product,
                (Opcode::MADD, _) => binary(&addend, "+", &product),
                _ => binary(&addend, "-", &product),
            };
            set(state, result);
        }
        // `smull`, `umull` and the accumulating forms: a widening multiply.
        Opcode::SMADDL | Opcode::UMADDL | Opcode::SMSUBL | Opcode::UMSUBL => {
            let product = binary(&value(state, &ops[1]), "*", &value(state, &ops[2]));
            let addend = value(state, &ops[3]);
            let result = match (opcode, addend.text.as_str()) {
                (_, "0") => product,
                (Opcode::SMADDL | Opcode::UMADDL, _) => binary(&addend, "+", &product),
                _ => binary(&addend, "-", &product),
            };
            set(state, result);
        }
        // A scalar widening multiply (`smull x0, w1, w2`).
        Opcode::SMULL | Opcode::UMULL if matches!(ops[1], Operand::Register(..)) => {
            set(state, binary(&value(state, &ops[1]), "*", &value(state, &ops[2])));
        }
        // A conditional compare: compares under the condition, else sets the flags it names.
        Opcode::CCMP | Opcode::CCMN => {
            let (Operand::Immediate(nzcv), Operand::ConditionCode(code)) = (ops[2], ops[3]) else { return Flow::Next };
            let guard = condition(state, code);
            state.guard_reads = depends(state);
            let (a, b) = (value(state, &ops[0]), value(state, &ops[1]));
            let how = if opcode == Opcode::CCMP { How::Difference } else { How::Sum };
            state.flags = Some(Comparison::new(a, b, how, bits(&ops[0])));
            state.guard = Some((guard, u8::try_from(nzcv & 0xf).unwrap_or(0)));
            return Flow::Next;
        }
        Opcode::SDIV | Opcode::UDIV => {
            let number = |operand: &Operand| signed_value(state, operand, opcode == Opcode::SDIV);
            let quotient = binary(&number(&ops[1]), "/", &number(&ops[2]));
            set(state, quotient);
        }
        Opcode::LSLV => set(state, binary(&value(state, &ops[1]), "<<", &value(state, &ops[2]))),
        Opcode::LSRV | Opcode::ASRV => {
            let shifted = signed_value(state, &ops[1], opcode == Opcode::ASRV);
            set(state, binary(&shifted, ">>", &value(state, &ops[2])));
        }
        Opcode::SMULH | Opcode::UMULH => {
            let (a, b) = (value(state, &ops[1]), value(state, &ops[2]));
            set(
                state,
                Value {
                    text: format!("__mulh({}, {})", a.text, b.text),
                    reads: a.reads | b.reads,
                    memory: a.memory || b.memory,
                    once: false,
                },
            );
        }
        Opcode::UBFM | Opcode::SBFM => {
            let source = value(state, &ops[1]);
            let (Operand::Immediate(rotate), Operand::Immediate(top)) = (ops[2], ops[3]) else { return Flow::Next };
            // A shift to the right keeps the sign or not (`asr`, `lsr`).
            let signed = opcode == Opcode::SBFM;
            let shifts = top + 1 == u32::from(bits(&ops[0]));
            let source = if shifts { signed_value(state, &ops[1], signed) } else { source };
            set(state, bitfield(signed, &source, rotate, top, u32::from(bits(&ops[0]))));
        }
        Opcode::CSEL | Opcode::CSINC | Opcode::CSINV | Opcode::CSNEG => {
            let Operand::ConditionCode(code) = ops[3] else { return Flow::Next };
            let cond = condition(state, code);
            state.flag_codes = context.flag_codes;
            let (a, b) = (value(state, &ops[1]), value(state, &ops[2]));
            let other = match opcode {
                Opcode::CSEL => b.text.clone(),
                Opcode::CSINC if b.text == "0" => "1".to_owned(),
                Opcode::CSINC => format!("({} + 1)", b.text),
                Opcode::CSINV => format!("~{}", b.text),
                _ => format!("-{}", b.text),
            };
            let text = match (a.text.as_str(), other.as_str()) {
                ("0", "1") => format!("!({cond})"),
                _ => format!("({cond} ? {} : {other})", a.text),
            };
            let (reads, memory) = depends(state);
            let (reads, memory) = (reads | a.reads | b.reads, memory || a.memory || b.memory);
            set(state, Value { text, reads, memory, once: false });
        }
        Opcode::FMOV | Opcode::MOVZ => set(state, value(state, &ops[1])),
        Opcode::FADD | Opcode::FSUB | Opcode::FMUL | Opcode::FDIV => {
            let op = match opcode {
                Opcode::FADD => "+",
                Opcode::FSUB => "-",
                Opcode::FMUL => "*",
                _ => "/",
            };
            set(state, binary(&value(state, &ops[1]), op, &value(state, &ops[2])));
        }
        Opcode::FNEG => {
            let v = value(state, &ops[1]);
            set(state, Value { text: format!("-{}", v.text), ..v });
        }
        Opcode::FABS | Opcode::FSQRT => {
            let v = value(state, &ops[1]);
            let name = if opcode == Opcode::FABS { "fabs" } else { "sqrt" };
            set(state, Value { text: format!("{name}({})", trim(&v.text)), ..v });
        }
        Opcode::SCVTF | Opcode::UCVTF | Opcode::FCVTZS | Opcode::FCVTZU | Opcode::FCVT => {
            let v = value(state, &ops[1]);
            let ty = match (&ops[0], opcode) {
                (Operand::SIMDRegister(SIMDSizeCode::S, _), _) => "f32",
                (Operand::SIMDRegister(_, _), _) => "f64",
                (_, Opcode::FCVTZU) => "u64",
                _ => "i64",
            };
            set(state, Value { text: format!("({ty}){}", v.text), ..v });
        }
        Opcode::FCMP | Opcode::FCMPE => {
            let (a, b) = (value(state, &ops[0]), value(state, &ops[1]));
            let bits = if matches!(ops[0], Operand::SIMDRegister(SIMDSizeCode::S, _)) { 32 } else { 64 };
            state.flags = Some(Comparison::new(a, b, How::Float, bits));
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
            state.finish(context.live_out);
            return Flow::Cond { cond: condition(state, code), neg: opposite(state, code), target };
        }
        Opcode::CBZ | Opcode::CBNZ => {
            let Some(target) = branch_target(instruction, context.pc) else { return Flow::Next };
            state.finish(context.live_out);
            let v = value(state, &ops[0]);
            let (op, other) = if opcode == Opcode::CBZ { ("==", "!=") } else { ("!=", "==") };
            let test = |op: &str| format!("{} {op} 0", v.text);
            return Flow::Cond { cond: test(op), neg: test(other), target };
        }
        Opcode::TBZ | Opcode::TBNZ => {
            let (Operand::Imm16(bit) | Operand::ImmShift(bit, _)) = ops[1] else { return Flow::Next };
            let Some(target) = branch_target(instruction, context.pc) else { return Flow::Next };
            state.finish(context.live_out);
            let v = value(state, &ops[0]);
            let (op, other) = if opcode == Opcode::TBZ { ("==", "!=") } else { ("!=", "==") };
            let test = |op: &str| format!("({} & {:#x}) {op} 0", v.text, 1_u64 << bit);
            return Flow::Cond { cond: test(op), neg: test(other), target };
        }
        Opcode::RET => {
            let value = context.returns.then(|| state.read(0));
            return Flow::Return(value.map_or_else(|| "return;".to_owned(), |v| format!("return {};", trim(&v.text))));
        }
        _ => {
            state.emit(format!("/* {} */", (context.text)()));
            if let Some(register) = dest {
                state.write(
                    register,
                    Value::constant(format!("__{}", (context.text)().split(' ').next().unwrap_or("op"))),
                );
            }
        }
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

/// `ubfm` and `sbfm` as the shift, extension or field extraction they encode.
fn bitfield(signed: bool, source: &Value, rotate: u32, top: u32, bits: u32) -> Value {
    let with = |text: String| Value { text, ..source.clone() };
    let s = &source.text;
    match (signed, rotate, top) {
        (false, 0, 7) => with(format!("(u8){s}")),
        (false, 0, 15) => with(format!("(u16){s}")),
        (true, 0, 7) => with(format!("(i8){s}")),
        (true, 0, 15) => with(format!("(i16){s}")),
        (true, 0, 31) => with(format!("(i32){s}")),
        (_, r, s_) if s_ == bits - 1 => with(format!("({s} >> {r})")),
        (false, r, s_) if s_ + 1 == r => with(format!("({s} << {})", bits - r)),
        (true, r, s_) if s_ >= r => {
            // The top bit of the field is its sign.
            let left = bits - 1 - s_;
            with(format!("((i{bits})({s} << {left}) >> {})", left + r))
        }
        (false, r, s_) if s_ >= r => with(format!("(({s} >> {r}) & {:#x})", (1_u64 << (s_ - r + 1)) - 1)),
        _ => with(format!("__bfm({s}, {rotate}, {top})")),
    }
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
    let mut values = read(state);
    let mut targets = vec![deref(&address, ty).text];
    if pair {
        targets.push(deref(&offset(&address, width(ty)), ty).text);
    }
    let locals = targets.iter().filter(|target| !target.starts_with('*'));
    for change in std::iter::once(Change::Memory).chain(locals.map(|local| Change::Slot(local))) {
        state.before_memory_change(change);
    }
    // The first store of a pair can change what the second one has read.
    if values.last().is_some_and(|second| pair && (second.memory || has_ident(&second.text, &targets[0]))) {
        values = read(state);
    }
    for (target, stored) in targets.iter().zip(&values) {
        state.emit(format!("{target} = {};", trim(&stored.text)));
    }
    if let Some((base, next)) = writeback {
        state.write(base, next);
    }
}

/// An address `bytes` further on.
fn offset(address: &Value, bytes: i64) -> Value {
    if let Some(local) = address.text.strip_prefix("&local_")
        && let Ok(at) = i64::from_str_radix(local, 16)
    {
        let next = at - bytes;
        let name = if next > 0 { format!("&local_{next:x}") } else { format!("&stack_{:x}", next.unsigned_abs()) };
        return Value::constant(name);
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
    let loaded = deref(&address, ty);
    if let Some(register) = register(&ops[0]) {
        state.write(register, loaded);
    }
    if pair && let Some(register) = register(&ops[1]) {
        state.write(register, deref(&offset(&address, width(ty)), ty));
    }
    if let Some((base, next)) = writeback {
        state.write(base, next);
    }
}

/// A call through a register holding `target` (an authenticated `blraa`).
fn call_through(state: &mut State, context: &Context<'_>, target: &Value) -> Flow {
    let name = wrap(trim(&target.text));
    let arguments: Vec<String> =
        (0..context.passes).map(|register| trim(&state.read(register).text).to_owned()).collect();
    let text = format!("{name}({})", arguments.join(", "));
    state.clobber(CLOBBERED);
    state.before_write(CLOBBERED);
    state.before_memory_change(Change::Call);
    if context.live_after & (gpr(0) | simd(0)) != 0 {
        state.emit(format!("{} = {text};", state.name(0)));
        state.assigned(0);
    } else {
        state.emit(format!("{text};"));
    }
    Flow::Next
}

/// A call (`bl`, `blr`) or a tail call (`b` out of the function): its arguments are the argument
/// registers the callee reads; its result is `x0` when the code after it reads `x0`.
fn call(state: &mut State, context: &Context<'_>, instruction: &Instruction, tail: bool) -> Flow {
    let (name, arity) = match instruction.opcode {
        // A call through a register calls the pointer it holds.
        Opcode::BLR => (wrap(trim(&value(state, &instruction.operands[0]).text)), usize::MAX),
        _ => branch_target(instruction, context.pc)
            .map_or_else(|| ("fn_unknown".to_owned(), 0), |target| (context.callee)(target)),
    };
    let arity = if arity == usize::MAX { context.passes } else { arity };
    let arguments: Vec<String> =
        (0..arity.min(8)).map(|register| trim(&state.read(register).text).to_owned()).collect();
    let text = format!("{name}({})", arguments.join(", "));
    // The values of the registers the call changes die with it (the ones it takes are in its
    // arguments); the values that read those registers, or memory, become statements first.
    state.clobber(CLOBBERED);
    state.before_write(CLOBBERED);
    state.before_memory_change(Change::Call);
    if tail {
        return Flow::Return(if context.returns { format!("return {text};") } else { format!("{text};") });
    }
    if context.fold_result {
        state.write(0, Value { text, reads: 0, memory: true, once: true });
    } else if context.live_after & (gpr(0) | simd(0)) != 0 {
        state.emit(format!("{} = {text};", state.name(0)));
        state.assigned(0);
    } else {
        state.emit(format!("{text};"));
    }
    Flow::Next
}

/// A constant as the x86-64 pseudo-C writes one: small values in decimal, the rest in hex.
pub fn number(value: u64) -> String {
    if value < 10 { value.to_string() } else { format!("{value:#x}") }
}
