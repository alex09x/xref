/*
 * XRef — the tests of the copy of an async state machine's state (#503, #517)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! The compiler tests the copy of the state where a run may resume: in the dispatch, in front of
//! a try with an await in it, and in the guard of a finally. On the first run the state is -1, and
//! the method reads as that run.

use super::super::super::il::{Instruction, Operand};
use super::super::iterator::int_of;

/// The state of the first run.
const FIRST: i64 = -1;

/// A test of the state read from `code[start]`, the load of its copy.
pub(super) struct Test {
    /// The last instruction of the test.
    pub end: usize,
    /// Where the first run goes when it jumps, `None` when it goes on.
    pub jump: Option<u32>,
}

/// The test that starts at `code[start]`, or `None` when it has no shape the compiler gives it.
pub(super) fn test(code: &[Instruction], start: usize) -> Option<Test> {
    let mut at = start + 1;
    let mut value = FIRST;
    // `ldc k; sub` or `ldc k; add` shifts the state, as before a `switch` or a range test.
    if let Some(k) = code.get(at).and_then(int_of)
        && matches!(code.get(at + 1).map(|i| i.name), Some("add" | "sub"))
    {
        value = if code[at + 1].name == "add" { value.wrapping_add(k) } else { value.wrapping_sub(k) };
        at += 2;
    }
    // A branch to the next instruction is dropped with what it would test: `pop`, or with a
    // constant to compare `pop; pop` (#517).
    if code.get(at)?.name == "pop" {
        return Some(Test { end: at, jump: None });
    }
    let compared = code.get(at).and_then(int_of);
    if compared.is_some() {
        if code.get(at + 1)?.name == "pop" && code.get(at + 2)?.name == "pop" {
            return Some(Test { end: at + 2, jump: None });
        }
        at += 1;
    }
    let branch = code.get(at)?;
    let taken = match (&branch.operand, compared) {
        (Operand::Targets(targets), None) if branch.name == "switch" => {
            usize::try_from(value).ok().and_then(|slot| targets.get(slot)).copied()
        }
        (Operand::Target(target), None) => takes(branch.name, value, 0, true)?.then_some(*target),
        (Operand::Target(target), Some(other)) => takes(branch.name, value, other, false)?.then_some(*target),
        _ => return None,
    };
    Some(Test { end: at, jump: taken })
}

/// Whether the branch `name` jumps for `value` against `other`; `unary` for `brtrue` and
/// `brfalse`. `None` for an instruction that is not a conditional branch.
fn takes(name: &str, value: i64, other: i64, unary: bool) -> Option<bool> {
    let name = name.strip_suffix(".s").unwrap_or(name);
    // The state is an int32: unsigned tests read its bits.
    let (a, b) = (i32::try_from(value).ok()?, i32::try_from(other).ok()?);
    let (ua, ub) = (a.cast_unsigned(), b.cast_unsigned());
    Some(match (name, unary) {
        ("brtrue" | "brinst", true) => a != 0,
        ("brfalse" | "brnull" | "brzero", true) => a == 0,
        ("beq", false) => a == b,
        ("bne.un", false) => ua != ub,
        ("bgt", false) => a > b,
        ("bgt.un", false) => ua > ub,
        ("bge", false) => a >= b,
        ("bge.un", false) => ua >= ub,
        ("blt", false) => a < b,
        ("blt.un", false) => ua < ub,
        ("ble", false) => a <= b,
        ("ble.un", false) => ua <= ub,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::takes;

    #[test]
    fn the_first_run_takes_the_branches_that_minus_one_takes() {
        assert_eq!(takes("brtrue.s", -1, 0, true), Some(true));
        assert_eq!(takes("brfalse.s", -1, 0, true), Some(false));
        assert_eq!(takes("bgt.un", -1, 1, false), Some(true));
        assert_eq!(takes("bne.un.s", -1, 0, false), Some(true));
        assert_eq!(takes("ble.un.s", -2, 1, false), Some(false));
        assert_eq!(takes("bge.s", -1, 0, false), Some(false));
        assert_eq!(takes("br", -1, 0, true), None);
    }
}
