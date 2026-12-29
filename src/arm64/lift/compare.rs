/*
 * XRef — AArch64 pseudo-C: the conditions of branches and selects
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! What a condition code says after `cmp`, `cmn`, `tst`, `fcmp` and their conditional forms. `hi` and `ls`
//! compare without a sign, `gt` and `le` with one, whatever types the operands have in C.

use yaxpeax_arm::armv8::a64::{Instruction, Opcode, Operand};

use super::access::Regs;
use super::insn::parse_number;
use super::state::{State, Value};
use crate::brackets::{is_one, negate, operators};
use crate::c_types::{cast, compared as operand};

/// How an instruction has set the flags.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    /// `cmp`, `subs`: by a difference.
    Difference,
    /// `cmn`, `adds`: by a sum, which compares with the second operand negated.
    Sum,
    /// `tst`, `ands`: by the bits that both have.
    Bits,
    /// `fcmp`.
    Float,
}

/// The operands of the last instruction that set the flags.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Comparison {
    pub left: String,
    pub right: String,
    pub how: How,
    /// The width of the operands.
    pub bits: u8,
    /// The registers that the operands name, and whether they read memory.
    pub reads: Regs,
    pub memory: bool,
    /// Whether one of the operands is a call, which runs where the condition is read.
    pub once: bool,
    /// The register that the difference, the sum or the bits go to.
    pub result: Option<usize>,
}

impl Comparison {
    /// The type of a variable that keeps an operand.
    pub fn kept_type(&self) -> &'static str {
        match (self.how == How::Float, self.bits) {
            (true, 32) => "f32",
            (true, _) => "f64",
            (false, 32) => "u32",
            _ => "u64",
        }
    }

    pub fn new(left: Value, right: Value, how: How, bits: u8) -> Self {
        let (reads, memory) = (left.reads | right.reads, left.memory || right.memory);
        let once = left.once || right.once;
        Self { left: left.text, right: right.text, how, bits, reads, memory, once, result: None }
    }

    /// The comparison of a variable with 0.
    pub fn with_zero(name: String, reads: Regs, bits: u8) -> Self {
        let right = "0".to_owned();
        Self { left: name, right, how: How::Difference, bits, reads, memory: false, once: false, result: None }
    }
}

/// What decides whether a conditional compare compares.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Guard {
    /// The condition under which it does, and the opposite.
    pub holds: String,
    pub fails: String,
    /// The flags that it sets when it does not (N 8, Z 4, C 2, V 1).
    pub nzcv: u8,
}

/// The condition codes that `instruction` reads from the flags, a bit for each.
pub fn codes_read(instruction: &Instruction) -> u16 {
    let codes = instruction.operands.iter().filter_map(|operand| match *operand {
        Operand::ConditionCode(code) => Some(code),
        _ => None,
    });
    let branch = match instruction.opcode {
        Opcode::Bcc(code) => Some(code),
        // The carry.
        Opcode::ADC | Opcode::ADCS | Opcode::SBC | Opcode::SBCS => Some(2),
        _ => None,
    };
    codes.chain(branch).fold(0, |mask, code| mask | 1 << (code & 15))
}

/// Whether `opcode` sets the flags anew.
pub const fn sets_flags(opcode: Opcode) -> bool {
    matches!(
        opcode,
        Opcode::SUBS
            | Opcode::ADDS
            | Opcode::ANDS
            | Opcode::BICS
            | Opcode::CCMP
            | Opcode::CCMN
            | Opcode::FCMP
            | Opcode::FCMPE
            | Opcode::FCCMP
            | Opcode::FCCMPE
            | Opcode::ADCS
            | Opcode::SBCS
    )
}

/// What a value made of the condition on the flags depends on: registers, whether it reads memory, and whether
/// it has a call. It has no text yet.
pub fn depends(state: &State) -> Value {
    let flags = state.flags.as_ref().map_or((0, false, false), |flags| (flags.reads, flags.memory, flags.once));
    let guard = if state.guard.is_none() { (0, false, false) } else { state.guard_reads };
    let (reads, memory, once) = (flags.0 | guard.0, flags.1 || guard.1, flags.2 || guard.2);
    Value { text: String::new(), reads, memory, once }
}

/// Whether condition `code` holds for the flags `nzcv` (N 8, Z 4, C 2, V 1).
const fn holds(code: u8, nzcv: u8) -> bool {
    let (n, z, c, v) = (nzcv & 8 != 0, nzcv & 4 != 0, nzcv & 2 != 0, nzcv & 1 != 0);
    let base = match code >> 1 {
        0 => z,
        1 => c,
        2 => n,
        3 => v,
        4 => c && !z,
        5 => n == v,
        6 => n == v && !z,
        _ => true,
    };
    if code & 1 == 1 && code != 15 { !base } else { base }
}

/// `left || right`, in brackets: the text can become a part of an `&&` (#538).
fn either(left: &str, right: &str) -> String {
    let side = |text: &str| {
        let both = operators(text).any(|(_, operator)| operator == "&&");
        if both { format!("({text})") } else { text.to_owned() }
    };
    format!("({} || {})", side(left), side(right))
}

/// The text of the condition a branch or select tests, from the last flag-setting instruction:
/// after a conditional compare, joined with the condition it compared under.
pub fn condition(state: &State, code: u8) -> String {
    let compared = compared(state, code);
    match &state.guard {
        Some(guard) if holds(code, guard.nzcv) => either(&guard.fails, &compared),
        Some(guard) => format!("{} && {compared}", guard.holds),
        None => compared,
    }
}

/// The opposite of [`condition`].
pub fn opposite(state: &State, code: u8) -> String {
    if code >= 14 {
        return "0".to_owned();
    }
    let compared = compared(state, code ^ 1);
    match &state.guard {
        Some(guard) if holds(code, guard.nzcv) => format!("{} && {compared}", guard.holds),
        Some(guard) => either(&guard.fails, &compared),
        None => compared,
    }
}

/// `left op right` of `bits` bits with (`signed`) or without a sign.
fn ordered(state: &State, (left, right): (&str, &str), op: &str, signed: bool, bits: u8) -> String {
    let types = &state.types;
    let kind = if signed { "i" } else { "u" };
    let cut = |text: &str| {
        let longer = if signed { types.is_longer(text, bits) } else { types.is_wide(text, bits) };
        if longer { cast(text, kind, bits) } else { text.to_owned() }
    };
    let (left, right) = (cut(left), cut(right));
    let (left, right) = if signed { (left, right) } else { types.sides(&left, &right, u32::from(bits)) };
    // C takes the types that the cut leaves.
    let casts = if signed { types.unsigned(&left, &right) } else { types.signed(&left, &right, bits) };
    let term = |text: String, casts: bool| if casts { cast(&text, kind, bits) } else { text };
    format!("{} {op} {}", term(left, casts.0), term(right, casts.1))
}

/// `right` of a `cmn` as the number that the instruction compares with.
fn negated(state: &State, right: &str, signed: bool, bits: u8) -> String {
    let Some(number) = parse_number(right) else {
        let text = if is_one(right) { negate(right) } else { format!("-({right})") };
        return state.types.computed_in(&text, u32::from(bits));
    };
    let wrapped = number.wrapping_neg() & (u64::MAX >> (64 - u32::from(bits)));
    if signed || number == 0 { format!("-{right}") } else { format!("{wrapped:#x}") }
}

/// The conditions on the carry of a sum: it is set when the sum is below its first operand.
fn carry(state: &State, flags: &Comparison, code: u8) -> String {
    let sum = state.types.computed_in(&format!("({} + {})", flags.left, flags.right), u32::from(flags.bits));
    let sum = cast(&sum, "u", flags.bits);
    let set = matches!(code, 2 | 8);
    let wraps = ordered(state, (&sum, operand(&flags.left)), if set { "<" } else { ">=" }, false, flags.bits);
    match code {
        8 => format!("({wraps} && {sum} != 0)"),
        9 => format!("({wraps} || {sum} == 0)"),
        _ => wraps,
    }
}

/// The condition `code` on the last comparison alone.
fn compared(state: &State, code: u8) -> String {
    let Some(flags) = &state.flags else {
        let name = state.joined.and_then(|start| super::crossing::joined(code, start));
        return name.unwrap_or_else(|| format!("__cond_{code}"));
    };
    let (left, right, bits) = (operand(&flags.left), operand(&flags.right), flags.bits);
    if code >= 14 {
        return "1".to_owned();
    }
    match flags.how {
        How::Float => return float(left, right, code),
        How::Bits => return bits_in_common(state, (left, right), code, bits),
        How::Difference | How::Sum => {}
    }
    let sum = flags.how == How::Sum;
    let signed = matches!(code, 10..=13);
    if sum && matches!(code, 2 | 3 | 8 | 9) && parse_number(right).is_none_or(|number| number == 0) {
        return carry(state, flags, code);
    }
    let right = if sum { negated(state, right, signed || code < 2, bits) } else { right.to_owned() };
    let op = match code {
        0 | 1 => {
            let term =
                |text: &str| if state.types.is_wide(text, bits) { cast(text, "u", bits) } else { text.to_owned() };
            let (left, right) = state.types.sides(&term(left), &term(&right), u32::from(bits));
            return format!("{left} {} {right}", if code == 0 { "==" } else { "!=" });
        }
        2 | 10 => ">=",
        3 | 11 => "<",
        8 | 12 => ">",
        9 | 13 => "<=",
        4 | 5 => {
            let sign = if sum { "+" } else { "-" };
            let difference = || format!("({} {sign} {})", flags.left, flags.right);
            let value =
                if right == "0" { left.to_owned() } else { state.types.computed_in(&difference(), u32::from(bits)) };
            return ordered(state, (&value, "0"), if code == 4 { "<" } else { ">=" }, true, bits);
        }
        6 => return format!("__overflow({left}, {right})"),
        _ => return format!("!__overflow({left}, {right})"),
    };
    ordered(state, (left, &right), op, signed, bits)
}

/// After `tst`: the carry and the overflow flag are clear.
fn bits_in_common(state: &State, (left, right): (&str, &str), code: u8, bits: u8) -> String {
    let value = if left == right { left.to_owned() } else { format!("({left} & {right})") };
    let whole = || if state.types.is_wide(&value, bits) { cast(&value, "u", bits) } else { value.clone() };
    let op = match code {
        0 => return format!("{} == 0", whole()),
        1 => return format!("{} != 0", whole()),
        3 | 7 | 9 => return "1".to_owned(),
        2 | 6 | 8 => return "0".to_owned(),
        4 | 11 => "<",
        5 | 10 => ">=",
        12 => ">",
        _ => "<=",
    };
    ordered(state, (&value, "0"), op, true, bits)
}

/// After `fcmp`. With a NaN C has no order: `lt`, `le`, `hi`, `hs` and `pl` hold then, too.
fn float(left: &str, right: &str, code: u8) -> String {
    match code {
        0 => format!("{left} == {right}"),
        1 => format!("{left} != {right}"),
        3 | 4 => format!("{left} < {right}"),
        2 | 5 => format!("!({left} < {right})"),
        8 => format!("!({left} <= {right})"),
        9 => format!("{left} <= {right}"),
        10 => format!("{left} >= {right}"),
        11 => format!("!({left} >= {right})"),
        12 => format!("{left} > {right}"),
        13 => format!("!({left} > {right})"),
        6 if left == right => format!("isnan({left})"),
        _ if left == right => format!("!isnan({left})"),
        // A constant is no NaN.
        6 | 7 if crate::float_alu::truth::is_constant(right) => {
            format!("{}isnan({left})", if code == 6 { "" } else { "!" })
        }
        6 => format!("(isnan({left}) || isnan({right}))"),
        _ => format!("!(isnan({left}) || isnan({right}))"),
    }
}

#[cfg(test)]
mod tests {
    use super::{Comparison, Guard, How, condition, opposite};
    use crate::arm64::lift::state::{State, Value};
    use crate::c_types::Declared;

    fn state(left: &str, right: &str, how: How) -> State {
        let types = [("x1", "u32"), ("x2", "i32"), ("x3", "u64")];
        let mut state = State::new(0);
        state.types = std::rc::Rc::new(
            types.into_iter().map(|(name, ty)| (name.to_owned(), Declared { ty, bits: 64 })).collect(),
        );
        state.flags = Some(Comparison::new(Value::constant(left), Value::constant(right), how, 32));
        state
    }

    #[test]
    fn a_comparison_has_the_sign_of_its_condition() {
        let digit = state("(*(i8 *)x3 - 0x3a)", "0xb", How::Sum);
        assert_eq!(condition(&digit, 8), "*(i8 *)x3 - 0x3a > 0xfffffff5");
        assert_eq!(opposite(&digit, 8), "*(i8 *)x3 - 0x3a <= 0xfffffff5");
        assert_eq!(condition(&digit, 12), "*(i8 *)x3 - 0x3a > -0xb");
        assert_eq!(condition(&digit, 0), "*(i8 *)x3 - 0x3a == -0xb");
        assert_eq!(condition(&state("x2", "x1", How::Sum), 13), "x2 <= (i32)(-x1)");
        assert_eq!(condition(&state("x1", "x3", How::Sum), 2), "(u32)(x1 + x3) < x1");
        assert_eq!(condition(&state("x2", "3", How::Sum), 3), "x2 < 0xfffffffd");
        assert_eq!(condition(&state("x1", "x1", How::Sum), 9), "((u32)(x1 + x1) >= x1 || (u32)(x1 + x1) == 0)");
        assert_eq!(condition(&state("(x2 - 0x30)", "9", How::Difference), 9), "(u32)(x2 - 0x30) <= 9");
        assert_eq!(condition(&state("x1", "9", How::Difference), 13), "(i32)x1 <= 9");
        assert_eq!(condition(&state("x2", "9", How::Difference), 13), "x2 <= 9");
        assert_eq!(condition(&state("x1", "x2", How::Difference), 4), "(i32)(x1 - x2) < 0");
        assert_eq!(condition(&state("x2", "x1", How::Difference), 7), "!__overflow(x2, x1)");
        assert_eq!(condition(&state("x1", "(x1 << 2)", How::Sum), 1), "x1 != -(x1 << 2)");
        assert_eq!(condition(&state("x2", "(x2 - 1)", How::Difference), 5), "(x2 - (x2 - 1)) >= 0");
        assert_eq!(condition(&state("(x1 & 0xff)", "7", How::Difference), 0), "(x1 & 0xff) == 7");
    }

    #[test]
    fn a_test_of_bits_clears_the_carry() {
        assert_eq!(condition(&state("x1", "x1", How::Bits), 13), "(i32)x1 <= 0");
        assert_eq!(condition(&state("x2", "0xff", How::Bits), 1), "(x2 & 0xff) != 0");
        assert_eq!(condition(&state("x2", "x2", How::Bits), 8), "0");
    }

    #[test]
    fn a_float_comparison_says_where_a_nan_goes() {
        let float = state("v0", "v1", How::Float);
        assert_eq!((condition(&float, 4), opposite(&float, 4)), ("v0 < v1".to_owned(), "!(v0 < v1)".to_owned()));
        assert_eq!((condition(&float, 11), opposite(&float, 11)), ("!(v0 >= v1)".to_owned(), "v0 >= v1".to_owned()));
    }

    #[test]
    fn a_conditional_compare_keeps_its_brackets() {
        let mut state = state("x1", "7", How::Difference);
        // cmp w2, #1; ccmp w1, #7, #4, ne; ccmp w1, #7, #0, eq
        state.guard = Some(Guard { holds: "x2 != 1".to_owned(), fails: "x2 == 1".to_owned(), nzcv: 4 });
        assert_eq!(condition(&state, 0), "(x2 == 1 || x1 == 7)");
        assert_eq!(opposite(&state, 0), "x2 != 1 && x1 != 7");
        state.guard = Some(Guard { holds: condition(&state, 0), fails: opposite(&state, 0), nzcv: 0 });
        assert_eq!(condition(&state, 0), "(x2 == 1 || x1 == 7) && x1 == 7");
        assert_eq!(opposite(&state, 0), "((x2 != 1 && x1 != 7) || x1 != 7)");
    }
}
