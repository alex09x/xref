/*
 * XRef — the status word of the x87 unit in pseudo-C
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Before the P6 a comparison of two x87 values went to the flags through the status word: `fcomp; fnstsw ax`
//! and then `sahf`, or `test ah, 0x41`. C0, C2 and C3 of that word (1, 4 and 0x40 in `ah`) say how the
//! values compare.

use iced_x86::{ConditionCode, Instruction, Mnemonic, OpKind, Register};

use crate::c_step::FnCtx;
use crate::cond::Flags;
use crate::expr::State;

/// What the last x87 instruction left in the condition bits of the status word.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    /// How two values compare.
    Compared(String, String),
    /// `fprem` has the whole remainder, so C2 is clear. The other bits have a part of the quotient.
    Whole,
}

/// C2 in `ah`.
const C2: u8 = 4;

/// C0, C2 and C3 in `ah` for a first value that is greater, less, equal, and for one that is no number.
const RELATIONS: [u8; 4] = [0, 0x01, 0x40, 0x45];

/// The word in C, when all of it is known.
pub fn text(status: &Status) -> Option<String> {
    let Status::Compared(one, other) = status else { return None };
    Some(format!("({one} > {other} ? 0 : {one} < {other} ? 0x100 : {one} == {other} ? 0x4000 : 0x4500)"))
}

/// The condition in C that `test ah, mask` and a jump with `cc` ask of a comparison.
pub fn condition(cc: ConditionCode, mask: u8, flags: &Flags) -> Option<String> {
    let holds = |bits: u8| {
        let left = bits & mask;
        match cc {
            ConditionCode::e => Some(left == 0),
            ConditionCode::ne => Some(left != 0),
            ConditionCode::p => Some(left.count_ones() % 2 == 0),
            ConditionCode::np => Some(left.count_ones() % 2 != 0),
            _ => None,
        }
    };
    let [greater, less, equal, unordered] = RELATIONS.map(holds);
    let (one, other) = (&flags.lhs, &flags.rhs);
    let ordered = |operator: &str| format!("({one} {operator} {other})");
    let not = |operator: &str| format!("!({one} {operator} {other})");
    let nan = format!("(isnan({one}) || isnan({other}))");
    Some(match (greater?, less?, equal?, unordered?) {
        (true, false, false, false) => ordered(">"),
        (false, true, false, false) => ordered("<"),
        (false, false, true, false) => ordered("=="),
        (true, false, true, false) => ordered(">="),
        (false, true, true, false) => ordered("<="),
        (true, true, false, true) => ordered("!="),
        (false, true, true, true) => not(">"),
        (true, false, true, true) => not("<"),
        (false, true, false, true) => not(">="),
        (true, false, false, true) => not("<="),
        (true, true, false, false) => format!("({one} < {other} || {one} > {other})"),
        (false, false, true, true) => format!("!({one} < {other} || {one} > {other})"),
        (false, false, false, true) => nan,
        (true, true, true, false) => format!("!{nan}"),
        (true, true, true, true) => "1".to_owned(),
        (false, false, false, false) => "0".to_owned(),
    })
}

/// How many instructions stand between `fnstsw ax` and the test at most.
const NEAR: usize = 6;

/// Whether `ah` still has the status word in front of `insns[at]`.
fn is_in_ah(insns: &[Instruction], at: usize) -> bool {
    let writes = |ins: &&Instruction| {
        ins.op0_kind() == OpKind::Register
            && ins.op0_register().full_register() == Register::RAX
            && !matches!(ins.mnemonic(), Mnemonic::Test | Mnemonic::Cmp)
    };
    let last = insns[at.saturating_sub(NEAR)..at].iter().rev().find(writes);
    last.is_some_and(|ins| matches!(ins.mnemonic(), Mnemonic::Fnstsw | Mnemonic::Fstsw))
}

/// The bits of `ah` that `ins` tests.
fn tested(ins: &Instruction) -> Option<u8> {
    let bits = crate::scan::immediates(ins).next().filter(|_| ins.mnemonic() == Mnemonic::Test)?;
    // The parity flag of `test ax, 0x4100` is that of the lowest byte, which says nothing.
    if ins.op0_register() == Register::AH { u8::try_from(bits & 0xff).ok() } else { None }
}

/// Whether `ins`, `insns[at]`, reads the status word in a way that [`step`] lifts.
fn reads(insns: &[Instruction], at: usize) -> bool {
    (insns[at].mnemonic() == Mnemonic::Sahf || tested(&insns[at]).is_some()) && is_in_ah(insns, at)
}

/// Whether nothing but tests that name the comparison read what `fnstsw ax`, the instruction `at`, writes.
pub fn is_only_tested(ctx: &FnCtx<'_>, at: usize, status: &Status) -> bool {
    let Some(web) = ctx.ssa.metas[at].def_web else { return false };
    let insns = &ctx.ssa.insns;
    let readers = (0..insns.len()).filter(|&index| {
        let meta = &ctx.ssa.metas[index];
        meta.read_webs[..usize::from(meta.read_cnt)].iter().any(|&(_, read)| read == web)
    });
    let writes = |index: usize| matches!(insns[index].mnemonic(), Mnemonic::Fnstsw | Mnemonic::Fstsw);
    let named = |index: usize| {
        let all = matches!(status, Status::Compared(..)) || tested(&insns[index]).is_none_or(|bits| bits == C2);
        all && reads(insns, index)
    };
    readers.into_iter().all(|index| writes(index) || named(index))
}

/// Lifts `sahf` and `test ah, 0x41` behind a comparison.
pub fn step(ctx: &FnCtx<'_>, state: &mut State, ins: &Instruction, ins_idx: usize) -> bool {
    if !reads(&ctx.ssa.insns, ins_idx) {
        return false;
    }
    state.flags = match (state.fpu_status.clone(), tested(ins)) {
        (Some(Status::Compared(one, other)), Some(mask)) => {
            Some(Flags { op: crate::cond::FlagOp::Status(mask), ..Flags::float_cmp(one, other) })
        }
        (Some(Status::Compared(one, other)), None) => Some(Flags::float_cmp(one, other)),
        // `fprem` runs again while C2 says that the remainder is not whole yet: `fmodl` has all of it.
        (Some(Status::Whole), Some(C2)) => Some(Flags::known(None, Some(("1".to_owned(), "0".to_owned())))),
        // `sahf` moves C2 to the parity flag.
        (Some(Status::Whole), None) => Some(Flags { op: crate::cond::FlagOp::Ordered, ..Flags::known(None, None) }),
        _ => return false,
    };
    true
}

#[cfg(test)]
mod tests {
    use iced_x86::ConditionCode as C;

    use super::{Status, condition, text};
    use crate::cond::Flags;

    #[test]
    fn the_bits_of_a_comparison() {
        let ask = |cc, mask| condition(cc, mask, &Flags::float_cmp("a".to_owned(), "b".to_owned()));
        // The tests of the Microsoft compilers.
        assert_eq!(ask(C::e, 0x41).as_deref(), Some("(a > b)"));
        assert_eq!(ask(C::ne, 0x41).as_deref(), Some("!(a > b)"));
        assert_eq!(ask(C::e, 0x01).as_deref(), Some("(a >= b)"));
        assert_eq!(ask(C::np, 0x05).as_deref(), Some("(a < b)"));
        assert_eq!(ask(C::np, 0x41).as_deref(), Some("(a <= b)"));
        assert_eq!(ask(C::np, 0x44).as_deref(), Some("(a == b)"));
        assert_eq!(ask(C::p, 0x44).as_deref(), Some("(a != b)"));
        assert_eq!(ask(C::b, 0x44), None);
    }

    #[test]
    fn only_a_comparison_has_a_word_in_c() {
        let compared = Status::Compared("a".to_owned(), "b".to_owned());
        assert_eq!(text(&compared).as_deref(), Some("(a > b ? 0 : a < b ? 0x100 : a == b ? 0x4000 : 0x4500)"));
        assert_eq!(text(&Status::Whole), None);
    }
}
