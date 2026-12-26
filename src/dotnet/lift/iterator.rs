/*
 * XRef — C# iterators read back from the state machine the compiler makes of them (#399)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Starting with v0.13.3 the `MoveNext` of the class the C# compiler makes of an iterator
//! (`<Name>d__N`) reads as the iterator. Its IL is rewritten before the blocks are structured:
//! the dispatch on `<>1__state` at the start becomes a jump to the code of state 0, each
//! `<>2__current = x; <>1__state = k; return true;` becomes `yield return x;` and a jump to where
//! state k resumes, the stores of -1 and -2 to `<>1__state` go, and `return false` becomes
//! `yield break;`. Read from `this`, `<>4__this` is `this`, a parameter's copy is the parameter
//! and a hoisted local is the local. When anything does not match (a state the dispatch does not
//! read as expected, a try region, a store of another state), the method stays as it is.

use std::collections::{BTreeSet, HashMap};

use super::super::assembly::{Assembly, MethodDef, TypeDef};
use super::super::il::{Clause, Instruction, Operand};
use super::super::tables::{FIELD, MEMBER_REF, table_of};
use super::Lifter;
use super::idioms::is_word;

/// The instruction a yield site becomes: it pops the state machine and the value it yields.
pub(super) const YIELD_RETURN: &str = "yield.return";
/// The instruction `return false` becomes; it ends its block.
pub(super) const YIELD_BREAK: &str = "yield.break";

const STATE: &str = "<>1__state";
const CURRENT: &str = "<>2__current";
const THIS: &str = "<>4__this";

/// An iterator's `MoveNext`, rewritten for the lifter.
pub(super) struct StateMachine {
    /// The IL with the state machine taken out.
    pub code: Vec<Instruction>,
    /// What each field of the state machine read from `this` reads as, by token.
    pub fields: HashMap<u32, String>,
    /// The locals nothing uses any more: the copies of the state and of `<>4__this`.
    pub hidden: BTreeSet<usize>,
    /// The name of the iterator method.
    pub name: String,
}

/// What the dispatch works with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Value {
    Int(i64),
    /// The state machine, `this` of `MoveNext`.
    Machine,
    /// `<>4__this`, the object the iterator method was called on.
    Owner,
}

/// Where the dispatch sends a state.
enum Outcome {
    /// To the code at this index.
    Enter(usize),
    /// To `return false`.
    Fail,
}

/// How an instruction uses a local.
#[derive(PartialEq, Eq)]
pub(super) enum Use {
    Load,
    Store,
    Address,
}

/// `MoveNext` of an iterator's state machine with the state machine taken out, or `None` when
/// `method` is not one or its code does not have the shape this reads.
pub(super) fn rewrite(
    assembly: &Assembly,
    method: &MethodDef,
    code: &[Instruction],
    clauses: &[Clause],
    in_use: &[String],
) -> Option<StateMachine> {
    let owner = assembly.type_def(method.owner)?;
    let name = owner.name.strip_prefix('<')?.split_once(">d__")?.0.to_owned();
    if method.name != "MoveNext" || assembly.method_sig(method.token)?.ret != "bool" {
        return None;
    }
    let fields: Vec<Option<String>> = code.iter().map(|instruction| field_name(assembly, instruction)).collect();
    let index_of: HashMap<u32, usize> =
        code.iter().enumerate().map(|(index, instruction)| (instruction.offset, index)).collect();
    let probe = Probe { code, fields: &fields, index_of: &index_of };
    let yields = yield_sites(code, &fields)?;
    let dispatch = probe.dispatch(&yields)?;
    let out = take_out(&probe, &dispatch, &yields)?;
    if !untouched(&out, &probe, clauses) {
        return None;
    }
    let names = readable_fields(assembly, owner, in_use);
    let fields = code
        .iter()
        .zip(&fields)
        .filter_map(|(instruction, field)| match instruction.operand {
            Operand::Token(token) => Some((token, names.get(field.as_deref()?)?.clone())),
            _ => None,
        })
        .collect();
    let hidden = dispatch.locals.keys().map(|&slot| usize::from(slot)).collect();
    Some(StateMachine { code: out, fields, hidden, name })
}

/// The dispatch at the start of `MoveNext`, as `Probe::dispatch` reads it.
struct Dispatch {
    /// The number of instructions it takes.
    prefix: usize,
    /// Where each state starts, by state.
    entries: HashMap<i64, usize>,
    /// The locals it copies the state and `<>4__this` to.
    locals: HashMap<u16, Value>,
    /// The instructions the code after it jumps to.
    targets: BTreeSet<usize>,
}

/// The code of a state machine with the dispatch, the state stores and the yield sites rewritten.
fn take_out(probe: &Probe<'_>, dispatch: &Dispatch, yields: &[(usize, i64)]) -> Option<Vec<Instruction>> {
    let code = probe.code;
    let prefix = dispatch.prefix;
    let start = |state: i64| Some(code[*dispatch.entries.get(&state)?].offset);
    let mut out = code.to_vec();
    for (slot, instruction) in out.iter_mut().zip(code).take(prefix) {
        *slot = like(instruction, "nop", Operand::None);
    }
    out[prefix - 1] = like(&code[prefix - 1], "br", Operand::Target(start(0)?));
    // The copy of the state is not read again; the copy of `<>4__this` reads as `this`.
    for (slot, instruction) in out.iter_mut().zip(code).skip(prefix) {
        if let Some((kind, local)) = local_of(instruction)
            && let Some(value) = dispatch.locals.get(&local)
        {
            if kind != Use::Load || *value != Value::Owner {
                return None;
            }
            *slot = like(instruction, "ldarg.0", Operand::None);
        }
    }
    for index in prefix..code.len() {
        if probe.resets(index) {
            for slot in &mut out[index..index + 3] {
                *slot = like(slot, "nop", Operand::None);
            }
        }
    }
    for &(index, state) in yields {
        out[index] = like(&code[index], YIELD_RETURN, Operand::None);
        for slot in &mut out[index + 1..index + 5] {
            *slot = like(slot, "nop", Operand::None);
        }
        out[index + 5] = like(&code[index + 5], "br", Operand::Target(start(state)?));
    }
    for index in prefix..code.len().saturating_sub(1) {
        if out[index + 1].name == "ret" && int_of(&code[index]) == Some(0) {
            // A jump to the `ret` would hand it a value from elsewhere.
            if dispatch.targets.contains(&(index + 1)) {
                return None;
            }
            // The last one ends the body as it is, so loops before it end where it begins.
            let last = index + 2 == code.len();
            out[index] = like(&code[index], "nop", Operand::None);
            out[index + 1] = like(&code[index + 1], if last { "nop" } else { YIELD_BREAK }, Operand::None);
        }
    }
    Some(out)
}

/// Whether what is left of the code no longer touches the state machine, and no try region holds
/// anything the rewrite changed.
fn untouched(out: &[Instruction], probe: &Probe<'_>, clauses: &[Clause]) -> bool {
    out.iter().zip(probe.code).zip(probe.fields).all(|((instruction, before), field)| {
        let state_field = matches!(field.as_deref(), Some(STATE | CURRENT));
        let changed = instruction.name != before.name && instruction.name != "ldarg.0";
        let in_try = clauses.iter().any(|clause| {
            clause.try_range.contains(&instruction.offset) || clause.handler_range.contains(&instruction.offset)
        });
        instruction.name != "ret"
            && !(state_field && matches!(instruction.operand, Operand::Token(_)))
            && !(changed && in_try)
    })
}

/// The yield sites, `this.<>2__current = x; this.<>1__state = k; return true;`: the index of the
/// store of the value and k. `None` when the value is stored another way.
fn yield_sites(code: &[Instruction], fields: &[Option<String>]) -> Option<Vec<(usize, i64)>> {
    let mut yields: Vec<(usize, i64)> = Vec::new();
    for (index, field) in fields.iter().enumerate() {
        if field.as_deref() != Some(CURRENT) {
            continue;
        }
        let tail = code.get(index + 1..index + 6)?;
        let state = int_of(&tail[1])?;
        let shape = code[index].name == "stfld"
            && tail[0].name == "ldarg.0"
            && tail[2].name == "stfld"
            && fields[index + 3].as_deref() == Some(STATE)
            && int_of(&tail[3]) == Some(1)
            && tail[4].name == "ret";
        if !shape || state < 1 || yields.iter().any(|&(_, k)| k == state) {
            return None;
        }
        yields.push((index, state));
    }
    (!yields.is_empty()).then_some(yields)
}

/// What the fields of the state machine `owner` read as: `<>4__this` as `this`, a parameter's
/// copy as its name, a hoisted local `<i>5__2` as `i` when no other name is the same.
pub(super) fn readable_fields(assembly: &Assembly, owner: &TypeDef, taken: &[String]) -> HashMap<String, String> {
    let all: Vec<&str> = owner
        .fields
        .clone()
        .filter_map(|row| assembly.fields.get(usize::try_from(row).ok()?.checked_sub(1)?))
        .map(|field| field.name.as_str())
        .collect();
    let mut names: HashMap<String, String> = HashMap::from([(THIS.to_owned(), "this".to_owned())]);
    for name in all.iter().filter(|name| is_plain(name)) {
        names.insert((*name).to_owned(), (*name).to_owned());
    }
    let hoisted: Vec<(&str, &str)> = all
        .iter()
        .filter_map(|field| {
            let (local, number) = field.strip_prefix('<')?.split_once(">5__")?;
            (is_plain(local) && number.parse::<u32>().is_ok()).then_some((*field, local))
        })
        .collect();
    for &(field, local) in &hoisted {
        let unique = hoisted.iter().filter(|(_, other)| *other == local).count() == 1;
        if unique && !names.values().any(|name| name == local) && !taken.iter().any(|name| name == local) {
            names.insert(field.to_owned(), local.to_owned());
        }
    }
    names
}

/// The dispatch at the start of `MoveNext`, run for one state at a time.
struct Probe<'a> {
    code: &'a [Instruction],
    fields: &'a [Option<String>],
    index_of: &'a HashMap<u32, usize>,
}

impl Probe<'_> {
    /// The dispatch: every state a yield stores, and 0, must reach code that resets the state,
    /// any other `return false`; the code it runs is a prefix of the method nothing jumps into.
    fn dispatch(&self, yields: &[(usize, i64)]) -> Option<Dispatch> {
        let max = yields.iter().map(|&(_, state)| state).max()?;
        let mut visited = BTreeSet::new();
        let mut locals = HashMap::new();
        let mut entries = HashMap::new();
        for state in -4..=max + 1 {
            let known = state == 0 || yields.iter().any(|&(_, k)| k == state);
            match (self.run(state, &mut visited, &mut locals)?, known) {
                (Outcome::Enter(index), true) => {
                    entries.insert(state, index);
                }
                (Outcome::Fail, false) => {}
                _ => return None,
            }
        }
        let prefix = visited.len();
        if prefix == 0 || !visited.iter().copied().eq(0..prefix) || entries.values().any(|&index| index < prefix) {
            return None;
        }
        let targets: BTreeSet<usize> = self.code[prefix..]
            .iter()
            .flat_map(targets_of)
            .map(|target| self.index_of.get(&target).copied())
            .collect::<Option<_>>()?;
        if targets.iter().any(|&index| index < prefix) || yields.iter().any(|&(index, _)| index < prefix) {
            return None;
        }
        Some(Dispatch { prefix, entries, locals, targets })
    }

    /// Whether the code at `index` is `this.<>1__state = -1;` (or -2), which starts the code of
    /// each state.
    fn resets(&self, index: usize) -> bool {
        let Some(three) = self.code.get(index..index + 3) else { return false };
        three[0].name == "ldarg.0"
            && matches!(int_of(&three[1]), Some(-1 | -2))
            && three[2].name == "stfld"
            && self.fields[index + 2].as_deref() == Some(STATE)
    }

    /// Where the dispatch sends `state`, adding the instructions it runs to `visited` and the
    /// locals it sets to `locals`; `None` for code a dispatch does not have.
    fn run(&self, state: i64, visited: &mut BTreeSet<usize>, locals: &mut HashMap<u16, Value>) -> Option<Outcome> {
        let mut stack: Vec<Value> = Vec::new();
        let mut index = 0;
        for _ in 0..256 {
            if stack.is_empty() && self.resets(index) {
                return Some(Outcome::Enter(index));
            }
            let instruction = self.code.get(index)?;
            visited.insert(index);
            let mut next = index + 1;
            let jump = |target: &u32| self.index_of.get(target).copied();
            match (instruction.name, &instruction.operand) {
                ("nop", _) => {}
                ("ldarg.0", _) => stack.push(Value::Machine),
                ("ldfld", _) => {
                    let value = match (stack.pop()?, self.fields[index].as_deref()) {
                        (Value::Machine, Some(STATE)) => Value::Int(state),
                        (Value::Machine, Some(THIS)) => Value::Owner,
                        _ => return None,
                    };
                    stack.push(value);
                }
                ("ret", _) => return (stack == [Value::Int(0)]).then_some(Outcome::Fail),
                ("br" | "br.s", Operand::Target(target)) => next = jump(target)?,
                ("switch", Operand::Targets(list)) => {
                    let Value::Int(value) = stack.pop()? else { return None };
                    if let Some(target) = usize::try_from(value).ok().and_then(|value| list.get(value)) {
                        next = jump(target)?;
                    }
                }
                (name, Operand::Target(target)) => {
                    let taken = match name.trim_end_matches(".s") {
                        "brfalse" | "brtrue" => {
                            let Value::Int(value) = stack.pop()? else { return None };
                            (value == 0) == name.starts_with("brfalse")
                        }
                        "beq" | "bne.un" => {
                            let (Value::Int(right), Value::Int(left)) = (stack.pop()?, stack.pop()?) else {
                                return None;
                            };
                            (left == right) == name.starts_with("beq")
                        }
                        _ => return None,
                    };
                    if taken {
                        next = jump(target)?;
                    }
                }
                ("add" | "sub", _) => {
                    let (Value::Int(right), Value::Int(left)) = (stack.pop()?, stack.pop()?) else { return None };
                    let value =
                        if instruction.name == "add" { left.checked_add(right) } else { left.checked_sub(right) };
                    stack.push(Value::Int(value?));
                }
                _ => {
                    if let Some(value) = int_of(instruction) {
                        stack.push(Value::Int(value));
                    } else {
                        match local_of(instruction)? {
                            (Use::Store, slot) => {
                                locals.insert(slot, stack.pop()?);
                            }
                            (Use::Load, slot) => stack.push(*locals.get(&slot)?),
                            (Use::Address, _) => return None,
                        }
                    }
                }
            }
            index = next;
        }
        None
    }
}

/// The name of the field an `ldfld`, `ldflda` or `stfld` names.
pub(super) fn field_name(assembly: &Assembly, instruction: &Instruction) -> Option<String> {
    let Operand::Token(token) = instruction.operand else { return None };
    if !matches!(instruction.name, "ldfld" | "ldflda" | "stfld") || !matches!(table_of(token), FIELD | MEMBER_REF) {
        return None;
    }
    assembly.token_text(token).rsplit("::").next().map(str::to_owned)
}

/// The constant an `ldc.i4` instruction pushes.
pub(super) fn int_of(instruction: &Instruction) -> Option<i64> {
    match (&instruction.operand, instruction.name) {
        (Operand::None, "ldc.i4.m1") => Some(-1),
        (Operand::None, name) => name.strip_prefix("ldc.i4.")?.parse().ok(),
        (Operand::Int(value), "ldc.i4" | "ldc.i4.s") => Some(*value),
        _ => None,
    }
}

/// How an instruction uses a local, and which.
pub(super) fn local_of(instruction: &Instruction) -> Option<(Use, u16)> {
    let name = instruction.name;
    let kind = if name.starts_with("ldloca") {
        Use::Address
    } else if name.starts_with("ldloc") {
        Use::Load
    } else if name.starts_with("stloc") {
        Use::Store
    } else {
        return None;
    };
    match &instruction.operand {
        Operand::Var(slot) => Some((kind, *slot)),
        Operand::None => name.rsplit('.').next()?.parse().ok().map(|slot| (kind, slot)),
        _ => None,
    }
}

/// The offsets an instruction may jump to.
fn targets_of(instruction: &Instruction) -> Vec<u32> {
    match &instruction.operand {
        Operand::Target(target) => vec![*target],
        Operand::Targets(list) => list.clone(),
        _ => Vec::new(),
    }
}

/// `instruction` as another one at the same offset.
pub(super) const fn like(instruction: &Instruction, name: &'static str, operand: Operand) -> Instruction {
    Instruction { offset: instruction.offset, code: instruction.code, name, operand }
}

/// `value` without the parentheses around all of it.
pub(super) fn unwrapped(value: &str) -> &str {
    let Some(inner) = value.strip_prefix('(').and_then(|value| value.strip_suffix(')')) else { return value };
    let mut depth = 0_usize;
    for c in inner.chars() {
        match c {
            '(' => depth += 1,
            ')' if depth == 0 => return value,
            ')' => depth -= 1,
            _ => {}
        }
    }
    inner
}

/// Whether `name` is a plain C# identifier.
fn is_plain(name: &str) -> bool {
    name.chars().next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_') && name.chars().all(is_word)
}

impl Lifter<'_> {
    /// `yield return x;` for a yield site.
    pub(super) fn yield_return(&mut self, indent: usize) {
        let value = self.pop();
        self.pop();
        // The caller runs before the next statement.
        self.calls("call", 0);
        self.push_line(indent, &format!("yield return {};", unwrapped(&value)));
    }

    /// An `ldfld`, `ldflda` or `stfld` of a field of an iterator's state machine: read from
    /// `this`, the field reads as its name (`this` for `<>4__this`); else as any other field.
    pub(super) fn iterator_field(&mut self, indent: usize, instruction: &Instruction, token: u32) {
        let depth = if instruction.name == "stfld" { 2 } else { 1 };
        let at = self.stack.len().checked_sub(depth);
        let on_this = at.and_then(|at| self.stack.get(at)).is_some_and(|object| object.text == "this");
        let Some(field) = self.fields.get(&token).filter(|_| on_this).cloned() else {
            self.token(indent, instruction, token);
            return;
        };
        let place = self.deobf.field_place(token);
        if instruction.name == "stfld" {
            let value = self.pop();
            self.pop();
            self.writes(&[place]);
            self.push_line(indent, &format!("{field} = {value};"));
        } else {
            self.pop();
            if instruction.name == "ldflda" {
                self.push_ref(&field, vec![place]);
            } else {
                self.reads(&[place]);
                self.push(field);
            }
        }
    }
}
