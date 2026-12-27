/*
 * XRef — C# async methods read back from the state machine the compiler makes of them (#415)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! The `MoveNext` of the struct (or class) the C# compiler makes of an async method
//! (`<Name>d__N` with a `<>t__builder` field) reads as the async method. Its IL is rewritten before
//! the blocks are structured, the same way `iterator` rewrites an iterator: the copy of
//! `<>1__state` at the start, every branch on that copy and every store to `<>1__state` go; each
//! awaiter round-trip (`a = x.GetAwaiter(); if (!a.IsCompleted) { ...suspend... } resume: ...;
//! a.GetResult()`) becomes `await x`, the outer `catch (Exception)` that hands the exception to
//! `SetException` goes with its try, and `builder.SetResult(v)` becomes `return v;`. A struct
//! awaitable kept in a local first (`ConfigureAwait`, `ValueTask`) is awaited as it is. When
//! anything of the state machine is left, the method prints as it is, with a note.

use std::collections::{BTreeSet, HashMap};

use super::super::assembly::{Assembly, MethodDef};
use super::super::il::{Clause, Instruction, Operand};
use super::Lifter;
use super::iterator::{Use, field_name, local_of, readable_fields, unwrapped};

mod state;
mod work;

use work::Work;

/// An await whose `GetResult` returns a value: pops the awaiter, pushes `await x`.
pub(super) const AWAIT: &str = "async.await";
/// An await whose `GetResult` returns nothing: pops the awaiter, prints `await x;`.
pub(super) const AWAIT_VOID: &str = "async.await.void";
/// `SetResult(v)`: pops v, prints `return v;`.
pub(super) const RETURN: &str = "async.return";

const STATE: &str = "<>1__state";
const BUILDER: &str = "<>t__builder";

/// An async method's `MoveNext`, rewritten for the lifter.
pub(super) struct AsyncMachine {
    /// The IL with the state machine taken out.
    pub code: Vec<Instruction>,
    /// The exception clauses without the one that hands exceptions to the builder.
    pub clauses: Vec<Clause>,
    /// What each field of the state machine read from `this` reads as, by token.
    pub fields: HashMap<u32, String>,
    /// The locals nothing uses any more: the copy of the state, the awaiters, the exception.
    pub hidden: BTreeSet<usize>,
    /// The name of the async method.
    pub name: String,
}

/// The name of the async method whose state machine's `MoveNext` `method` is.
pub(super) fn machine_of(assembly: &Assembly, method: &MethodDef) -> Option<String> {
    let owner = assembly.type_def(method.owner)?;
    let has_builder = owner
        .fields
        .clone()
        .filter_map(|row| assembly.fields.get(usize::try_from(row).ok()?.checked_sub(1)?))
        .any(|field| field.name == BUILDER);
    (method.name == "MoveNext" && has_builder).then(|| started_by(&owner.name).unwrap_or(&owner.name).to_owned())
}

/// The method a state machine type is named after: `Run` of `<Run>d__3`, `<Run>b__0` of the lambda's
/// `<<Run>b__0>d`, `<Run>g__Inner|0` of a local function's (#466).
fn started_by(ty: &str) -> Option<&str> {
    let rest = ty.strip_prefix('<')?;
    let mut depth = 1;
    let end = rest.char_indices().find_map(|(at, c)| {
        depth += i32::from(c == '<') - i32::from(c == '>');
        (depth == 0).then_some(at)
    })?;
    rest[end + 1..].starts_with('d').then(|| &rest[..end])
}

/// For the method that starts an async state machine, the `MoveNext` that holds its body and
/// where it starts.
pub(super) fn kickoff(assembly: &Assembly, code: &[Instruction]) -> Option<String> {
    let machine = code.iter().find_map(|instruction| {
        let Operand::Token(token) = instruction.operand else { return None };
        if !matches!(instruction.name, "stfld" | "ldflda") {
            return None;
        }
        let text = assembly.token_text(token);
        let (owner, field) = text.rsplit_once("::")?;
        (field == BUILDER).then(|| owner.to_owned())
    })?;
    let wanted = format!("{machine}::MoveNext");
    let body = assembly.methods.iter().find(|method| assembly.method_name(method.token) == wanted)?;
    let at = body.body.as_ref().map(|(va, _)| format!(" at {va:#x}")).unwrap_or_default();
    Some(format!("async: the body is in {wanted}{at}"))
}

/// `MoveNext` of an async method's state machine with the state machine taken out, or `None` when
/// `method` is not one or its code does not have the shape this reads.
pub(super) fn rewrite(
    assembly: &Assembly,
    method: &MethodDef,
    code: &[Instruction],
    clauses: &[Clause],
    in_use: &[String],
) -> Option<AsyncMachine> {
    let name = machine_of(assembly, method)?;
    let fields: Vec<Option<String>> = code.iter().map(|instruction| field_name(assembly, instruction)).collect();
    let calls: Vec<String> = code
        .iter()
        .map(|instruction| match (instruction.name, &instruction.operand) {
            ("call" | "callvirt", Operand::Token(token)) => assembly.token_text(*token),
            _ => String::new(),
        })
        .collect();
    // `int state = this.<>1__state;`
    let ("ldarg.0", Some(STATE), Some((Use::Store, state))) =
        (code.first()?.name, fields.get(1)?.as_deref(), local_of(code.get(2)?))
    else {
        return None;
    };
    let mut work = Work {
        assembly,
        code,
        fields: &fields,
        calls: &calls,
        index_of: code.iter().enumerate().map(|(index, instruction)| (instruction.offset, index)).collect(),
        state,
        out: code.to_vec(),
        hidden: BTreeSet::from([usize::from(state)]),
    };
    work.nop(0..=2);
    let kept = work.take_handler(clauses)?;
    if work.take_awaits()? == 0 {
        return None;
    }
    work.take_state()?;
    work.tidy_jumps(&kept);
    if work.left() {
        return None;
    }
    let Work { out, mut hidden, .. } = work;
    hidden.retain(|&slot| {
        !out.iter().any(|instruction| local_of(instruction).is_some_and(|(_, at)| usize::from(at) == slot))
    });
    let owner = assembly.type_def(method.owner)?;
    let names = readable_fields(assembly, owner, in_use);
    let fields = code
        .iter()
        .zip(&fields)
        .filter_map(|(instruction, field)| match instruction.operand {
            Operand::Token(token) => Some((token, names.get(field.as_deref()?)?.clone())),
            _ => None,
        })
        .collect();
    Some(AsyncMachine { code: out, clauses: kept, fields, hidden, name })
}

impl Lifter<'_> {
    /// `await x` for the awaiter `x.GetAwaiter()` on the stack: pushed when it has a value, else
    /// printed.
    pub(super) fn await_value(&mut self, indent: usize, void: bool) {
        let value = self.pop();
        // Any code may run before the method goes on.
        self.calls("call", 0);
        let text = format!("await {}", value.strip_suffix(".GetAwaiter()").unwrap_or(&value));
        if void {
            self.push_line(indent, &format!("{text};"));
        } else {
            self.push(text);
        }
    }

    /// `return v;` for `SetResult(v)`.
    pub(super) fn async_return(&mut self, indent: usize) {
        let value = self.pop();
        self.push_line(indent, &format!("return {};", unwrapped(&value)));
    }
}

#[cfg(test)]
mod tests {
    use super::started_by;

    #[test]
    fn a_state_machine_is_named_after_its_method_lambda_or_local_function() {
        assert_eq!(started_by("<Run>d__3"), Some("Run"));
        assert_eq!(started_by("<<Run>b__0>d"), Some("<Run>b__0"));
        assert_eq!(started_by("<<Run>g__Inner|0>d`1"), Some("<Run>g__Inner|0"));
        assert_eq!(started_by("<<Main>$>d__0"), Some("<Main>$"));
        assert_eq!(started_by("<>c__DisplayClass2_0"), None);
        assert_eq!(started_by("Worker"), None);
    }
}
