/*
 * XRef — how deep the x87 stack is at each instruction
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! How many values the x87 stack holds before each instruction, and which calls leave one there. The stack is
//! empty in front of a call, but for the arguments of a few helpers of the C runtime, so a value that the code
//! takes and never put there is the result of the last call.

use std::collections::{HashMap, HashSet};
use std::ops::Range;

use iced_x86::{FlowControl, Instruction, InstructionInfoFactory, Mnemonic, OpAccess, OpKind, Register};

use super::{Stack, is_x87};
use crate::image::{Image, Slot};
use crate::listing::{goes_out, is_call};
use crate::scan::{branch_target, decode};
use crate::tables::Table;

/// How many values a function finds on the stack at most: `_CIpow` takes two.
const MOST_PARAMETERS: usize = 2;
/// How many functions in a row pass on what the next one returns.
const MOST_PASSED: usize = 16;

/// What a function leaves in `st(0)`, by its own code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Leaves {
    Nothing,
    Number,
    /// What the function at this address leaves.
    As(u64),
}

/// A place in the function: the depth of the stack, and the last call when nothing says what it returns.
type Place = (usize, Option<usize>);

/// Why the depths do not fit yet.
enum Wrong {
    /// The call with this index returns a number.
    Returns(usize),
    /// The code takes so many values more than there are, and no call can have left them.
    Missing(usize),
    /// Nothing explains it.
    Unknown,
}

/// What a call does with the stack.
#[derive(Clone, Copy, Default)]
struct Effect {
    takes: usize,
    /// Whether it leaves a number, when that is known.
    returns: Option<bool>,
    ends: bool,
}

/// The depth behind `ins`; else how many values it misses.
fn behind(factory: &mut InstructionInfoFactory, ins: &Instruction, depth: usize) -> Result<usize, usize> {
    let moves = ins.fpu_stack_increment_info();
    let pushes = usize::try_from(-moves.increment()).unwrap_or(0);
    let pops = usize::try_from(moves.increment()).unwrap_or(0);
    let used = factory.info(ins).used_registers().iter().filter(|used| used.register().is_st());
    // A push writes places that are new.
    let used = used.filter(|used| pushes == 0 || !matches!(used.access(), OpAccess::Write | OpAccess::CondWrite));
    let needs = used.map(|used| used.register() as usize - Register::ST0 as usize + 1).max().unwrap_or(0).max(pops);
    if matches!(ins.mnemonic(), Mnemonic::Fninit | Mnemonic::Finit | Mnemonic::Fnsave | Mnemonic::Fsave) {
        return Ok(0);
    }
    if needs > depth { Err(needs - depth) } else { Ok(depth + pushes - pops) }
}

fn calls(ins: &Instruction) -> bool {
    matches!(ins.flow_control(), FlowControl::Call | FlowControl::IndirectCall)
}

/// The name of the import that `ins` calls or jumps to.
fn import<'a>(image: &'a Image, ins: &Instruction) -> Option<&'a str> {
    if ins.op0_kind() == OpKind::Memory {
        let slot = crate::scan::memory_address(ins).and_then(|at| image.slot(at));
        return if let Some(Slot::Import(name)) = slot { Some(name) } else { None };
    }
    crate::runtime::plt_import(image, branch_target(ins)?)
}

/// What the name of an import says: the functions of `math.h` for a `long double`, on 32-bit x86 all of them,
/// and the helpers of the Microsoft runtime, which find their arguments on the stack.
fn imported(name: &str) -> Effect {
    let name = name.split('@').next().unwrap_or(name);
    let number = |name: &str| crate::sig::xmm::import_float_sig(name).is_some();
    if let Some(helper) = name.strip_prefix("_CI") {
        let takes = if matches!(helper, "pow" | "fmod" | "atan2") { 2 } else { 1 };
        return Effect { takes, returns: Some(true), ends: false };
    }
    if name.starts_with("_ftol") {
        return Effect { takes: 1, returns: Some(false), ends: false };
    }
    let others = matches!(name, "strtod" | "strtof" | "atof" | "ldexp" | "frexp" | "modf" | "difftime" | "scalbn");
    let short = crate::abi::ptr() == 4 && (number(name) || others);
    let long = name.strip_suffix('l').is_some_and(number)
        || matches!(name, "strtold" | "ldexpl" | "frexpl" | "modfl" | "scalbnl" | "logbl");
    let ends = crate::callee_meta::import_sig(name).is_some_and(|sig| sig.noreturn);
    Effect { takes: 0, returns: (short || long).then_some(true), ends }
}

/// How many values the function at `start` finds on the stack, as its first instructions show.
fn parameters(image: &Image, start: u64) -> usize {
    let Some(function) = image.function_at(start).filter(|function| function.start == start) else { return 0 };
    let Some(code) = image.code(&function) else { return 0 };
    let mut factory = InstructionInfoFactory::new();
    let (mut depth, mut found, mut ended) = (0, 0, false);
    decode(&code[..code.len().min(64)], start, |ins| {
        ended |= ins.flow_control() != FlowControl::Next;
        if ended || !is_x87(ins) {
            return;
        }
        depth = behind(&mut factory, ins, depth).unwrap_or_else(|missing| {
            found += missing;
            behind(&mut factory, ins, depth + missing).unwrap_or(0)
        });
    });
    if found > MOST_PARAMETERS { 0 } else { found }
}

struct Function<'a> {
    image: &'a Image,
    insns: &'a [Instruction],
    succs: Vec<Vec<usize>>,
    effects: HashMap<usize, Effect>,
}

/// The lowest `count` places, as bits.
fn below(count: usize) -> u8 {
    u8::MAX.checked_shr(8_u32.saturating_sub(u32::try_from(count).unwrap_or(8))).unwrap_or(0)
}

/// The places of the stack that `ins` reads and writes, as bits from the bottom, with `depth` values on it.
fn touched(factory: &mut InstructionInfoFactory, ins: &Instruction, depth: usize) -> (u8, u8) {
    let pushes = ins.fpu_stack_increment_info().increment() < 0;
    let bit = |place: Option<usize>| place.filter(|&place| place < 8).map_or(0, |place| 1_u8 << place);
    let (mut reads, mut writes) = (0, 0);
    // `fstp st(0)` only drops the value.
    let drops = matches!(ins.mnemonic(), Mnemonic::Fstp | Mnemonic::Ffreep) && ins.op0_register() == Register::ST0;
    for used in factory.info(ins).used_registers().iter().filter(|used| used.register().is_st() && !drops) {
        let index = used.register() as usize - Register::ST0 as usize;
        if !matches!(used.access(), OpAccess::Write | OpAccess::CondWrite) {
            reads |= bit(depth.checked_sub(index + 1));
        }
        if used.access() == OpAccess::Write {
            // What a push writes stands above the values before it.
            writes |= bit(if pushes { Some(depth) } else { depth.checked_sub(index + 1) });
        }
    }
    (reads, writes)
}

/// The depth before each instruction, and at each way out of the function.
struct Depths {
    places: Vec<Option<Place>>,
    ends: Vec<Place>,
}

impl<'a> Function<'a> {
    fn new(image: &'a Image, range: &Range<u64>, insns: &'a [Instruction], tables: &[Table]) -> Self {
        let at = |ip: u64| insns.binary_search_by_key(&ip, Instruction::ip).ok();
        let runtime = crate::runtime::RuntimeMap::default();
        let of_target = |target: u64| Effect {
            takes: parameters(image, target),
            returns: None,
            ends: crate::callee_meta::is_target_noreturn(image, &runtime, target),
        };
        let direct = |ins: &Instruction| branch_target(ins).map(of_target).unwrap_or_default();
        let effect = |ins: &Instruction| import(image, ins).map_or_else(|| direct(ins), imported);
        let out = |ins: &Instruction| calls(ins) || goes_out(ins, range);
        let effects: HashMap<usize, Effect> =
            insns.iter().enumerate().filter(|(_, ins)| out(ins)).map(|(at, ins)| (at, effect(ins))).collect();
        let next_of = |(index, ins): (usize, &Instruction)| -> Vec<usize> {
            let next = at(ins.next_ip());
            let target = branch_target(ins).filter(|target| range.contains(target)).and_then(at);
            match ins.flow_control() {
                FlowControl::Return | FlowControl::Interrupt | FlowControl::Exception => Vec::new(),
                FlowControl::ConditionalBranch => target.into_iter().chain(next).collect(),
                FlowControl::UnconditionalBranch | FlowControl::IndirectBranch => {
                    match tables.iter().find(|table| table.jumps_at(ins.ip())) {
                        Some(table) => table.arms.iter().filter_map(|&arm| at(arm)).collect(),
                        None if is_call(ins, range) => Vec::new(),
                        None => target.into_iter().collect(),
                    }
                }
                _ if effects.get(&index).is_some_and(|effect| effect.ends) => Vec::new(),
                _ => next.into_iter().collect(),
            }
        };
        let succs = insns.iter().enumerate().map(next_of).collect();
        Self { image, insns, succs, effects }
    }

    /// One pass with `found` values at the entry, the calls in `results` returning a number.
    fn depths(&self, found: usize, results: &HashSet<usize>) -> Result<Depths, Wrong> {
        let mut factory = InstructionInfoFactory::new();
        let mut places: Vec<Option<Place>> = vec![None; self.insns.len()];
        let (mut work, mut ends) = (Vec::new(), Vec::new());
        if let Some(first) = places.first_mut() {
            *first = Some((found, None));
            work.push(0);
        }
        let blame = |call: Option<usize>, missing: usize| match call {
            Some(call) => Wrong::Returns(call),
            None if missing > 0 => Wrong::Missing(missing),
            None => Wrong::Unknown,
        };
        // Two depths for one place: the way with one value less had a call that left it.
        let differ = |(one, call): Place, (other, last): Place| {
            if one + 1 == other {
                blame(call, 0)
            } else if other + 1 == one {
                blame(last, 0)
            } else {
                Wrong::Unknown
            }
        };
        while let Some(at) = work.pop() {
            let (Some(place), ins) = (places[at], &self.insns[at]) else { continue };
            let (depth, last) = place;
            let mut after = place;
            if let Some(effect) = self.effects.get(&at) {
                let rest = depth.checked_sub(effect.takes).ok_or_else(|| blame(last, effect.takes - depth))?;
                after = match effect.returns {
                    Some(returns) => (rest + usize::from(returns), None),
                    None if results.contains(&at) => (rest + 1, None),
                    None => (rest, Some(at)),
                };
                if !calls(ins) {
                    ends.push(after);
                    // The way that does not jump goes on as before.
                    after = place;
                }
            } else if ins.flow_control() == FlowControl::Return {
                ends.push(place);
            } else if is_x87(ins) {
                after.0 = behind(&mut factory, ins, depth).map_err(|missing| blame(last, missing))?;
            }
            if after.0 > 8 {
                return Err(Wrong::Unknown);
            }
            for &next in &self.succs[at] {
                match places[next] {
                    None => {
                        places[next] = Some(after);
                        work.push(next);
                    }
                    Some(known) if known.0 == after.0 => {}
                    Some(known) => return Err(differ(known, after)),
                }
            }
        }
        if let Some(&(depth, _)) = ends.iter().find(|(depth, _)| *depth > 0)
            && let Some(&less) = ends.iter().find(|end| end.0 < depth)
        {
            return Err(differ(less, (depth, None)));
        }
        Ok(Depths { places, ends })
    }

    /// The depths with every call that must return a number doing so.
    fn solve(&self, mut results: HashSet<usize>) -> Option<(Depths, HashSet<usize>, usize)> {
        let first = results.clone();
        let mut found = 0;
        for _ in 0..=self.effects.len() + MOST_PARAMETERS {
            match self.depths(found, &results) {
                Ok(depths) => return Some((depths, results, found)),
                Err(Wrong::Returns(call)) if results.insert(call) => {}
                Err(Wrong::Missing(missing)) if found + missing <= MOST_PARAMETERS => {
                    found += missing;
                    results.clone_from(&first);
                }
                Err(_) => return None,
            }
        }
        None
    }

    /// The function whose result this one can return, by the calls in front of its ends.
    fn passed(&self, depths: &Depths) -> Option<u64> {
        if depths.ends.iter().any(|&(depth, _)| depth > 0) {
            return None;
        }
        let last = depths.ends.iter().map(|&(_, call)| call).collect::<Option<Vec<usize>>>()?;
        last.first().and_then(|&call| branch_target(&self.insns[call]))
    }

    /// What the function leaves in `st(0)`; nothing when its depths do not fit.
    fn leaves(&self) -> Leaves {
        let Some((depths, ..)) = self.solve(HashSet::new()) else { return Leaves::Nothing };
        if depths.ends.first().is_some_and(|&(depth, _)| depth == 1) {
            return Leaves::Number;
        }
        self.passed(&depths).map_or(Leaves::Nothing, Leaves::As)
    }

    /// The places of the stack that some code behind each instruction still reads, as bits.
    fn live(&self, depths: &Depths, results: &HashSet<usize>) -> Vec<u8> {
        let mut factory = InstructionInfoFactory::new();
        let touched = |at: usize| {
            let depth = depths.places[at].map_or(0, |(depth, _)| depth);
            let ins = &self.insns[at];
            if let Some(effect) = self.effects.get(&at) {
                let rest = depth.saturating_sub(effect.takes);
                let result = effect.returns == Some(true) || results.contains(&at);
                return (below(depth) & !below(rest), if result { 1 << rest.min(7) } else { 0 });
            }
            if ins.flow_control() == FlowControl::Return {
                return (below(depth), 0);
            }
            if is_x87(ins) { touched(&mut factory, ins, depth) } else { (0, 0) }
        };
        let touched: Vec<(u8, u8)> = (0..self.insns.len()).map(touched).collect();
        let mut before = vec![0_u8; self.insns.len()];
        let after = |before: &[u8], at: usize| self.succs[at].iter().fold(0, |live, &next| live | before[next]);
        loop {
            let mut changed = false;
            for at in (0..self.insns.len()).rev() {
                let (reads, writes) = touched[at];
                let live = after(&before, at) & !writes | reads;
                changed |= std::mem::replace(&mut before[at], live) != live;
            }
            if !changed {
                return (0..self.insns.len()).map(|at| after(&before, at)).collect();
            }
        }
    }

    fn stack(&self) -> Option<Stack> {
        let (mut depths, mut results, mut parameters) = self.solve(HashSet::new())?;
        if self.passed(&depths).is_some_and(|target| returns_number(self.image, target)) {
            let ends = depths.ends.iter().filter_map(|&(_, call)| call);
            (depths, results, parameters) = self.solve(results.iter().copied().chain(ends).collect())?;
        }
        let ip = |at: usize| self.insns[at].ip();
        let before = depths.places.iter().enumerate().filter_map(|(at, place)| Some((ip(at), (*place)?.0)));
        let known = self.effects.iter().filter(|(_, effect)| effect.returns == Some(true)).map(|(&at, _)| at);
        let takes = self.effects.iter().filter(|(_, effect)| effect.takes > 0);
        let live = self.live(&depths, &results);
        Some(Stack {
            before: before.collect(),
            live: live.into_iter().enumerate().map(|(at, live)| (ip(at), live)).collect(),
            results: results.iter().copied().chain(known).map(ip).collect(),
            takes: takes.map(|(&at, effect)| (ip(at), effect.takes)).collect(),
            parameters,
            returns: depths.ends.first().is_some_and(|&(depth, _)| depth == 1),
            known: true,
            modes: super::rounding::modes(self.image, self.insns, &self.succs),
            ..Stack::default()
        })
    }
}

/// The function whose result one without x87 instructions returns, when that is a number: nothing else can
/// take it from the stack. That is the last one it calls.
fn last_call(insns: &[Instruction], range: &Range<u64>) -> Option<usize> {
    let end = insns.iter().position(|ins| ins.flow_control() == FlowControl::Return).unwrap_or(insns.len());
    let out = |ins: &Instruction| calls(ins) || goes_out(ins, range);
    insns[..end].iter().rposition(out).or_else(|| insns.iter().position(out))
}

/// What the function at `start` leaves in `st(0)`, by its own code.
fn leaves(image: &Image, start: u64) -> Leaves {
    let known = image.metadata.x87_leaves.lock().ok().and_then(|known| known.get(&start).copied());
    if let Some(leaves) = known {
        return leaves;
    }
    let read = || {
        let function = image.function_at(start).filter(|function| function.start == start)?;
        let mut insns = Vec::new();
        decode(image.code(&function)?, start, |ins| insns.push(*ins));
        if insns.iter().any(is_x87) {
            let tables = crate::tables::tables_with_exits(image, &function);
            return Some(Function::new(image, &function, &insns, &tables).leaves());
        }
        let last = &insns[last_call(&insns, &function)?];
        let number = |name: &str| (imported(name).returns == Some(true)).then_some(Leaves::Number);
        import(image, last).map_or_else(|| branch_target(last).map(Leaves::As), number)
    };
    let leaves = read().unwrap_or(Leaves::Nothing);
    if let Ok(mut known) = image.metadata.x87_leaves.lock() {
        known.insert(start, leaves);
    }
    leaves
}

/// Whether the function at `start` returns with a number in `st(0)`.
fn returns_number(image: &Image, mut start: u64) -> bool {
    for _ in 0..MOST_PASSED {
        if let Some(name) = crate::runtime::plt_import(image, start) {
            return imported(name).returns == Some(true);
        }
        match leaves(image, start) {
            Leaves::Number => return true,
            Leaves::Nothing => return false,
            Leaves::As(next) => start = next,
        }
    }
    false
}

/// The x87 stack of the function with the code `insns`; none when the function has nothing to do with it.
pub fn stack(image: &Image, range: &Range<u64>, insns: &[Instruction], tables: &[Table]) -> Option<Stack> {
    if insns.iter().any(is_x87) {
        let function = Function::new(image, range, insns, tables);
        let modes = || super::rounding::modes(image, insns, &function.succs);
        return Some(function.stack().unwrap_or_else(|| Stack { modes: modes(), ..Stack::default() }));
    }
    let last = &insns[last_call(insns, range)?];
    let of_target = || branch_target(last).is_some_and(|target| returns_number(image, target));
    let returns = import(image, last).map_or_else(of_target, |name| imported(name).returns == Some(true));
    // Nothing here takes the number from the stack, so the function returns it.
    if returns { Function::new(image, range, insns, tables).stack().filter(|stack| stack.returns) } else { None }
}
