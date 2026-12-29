/*
 * XRef — which push of 32-bit code each call takes
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! `push x; call next; push eax; call two` passes `x` to the second call, and `push x; je L; ...; push eax;
//! call two` passes a value that another block has pushed. So the arguments go by their places on the stack: a
//! walk over the blocks finds what stands at each place in front of each call and which instruction put it there.
//! A value that its call would read too late, behind another call or a store, gets the name of its place.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use iced_x86::{FlowControl, Instruction, Mnemonic, OpKind, Register};

use crate::graph::call_target;
use crate::image::{Image, Slot};
use crate::stack_frame::StackSlot;
use crate::stack_pointer::{Code, Track};

/// What a call finds on the stack.
#[derive(Clone, Copy, Debug, Default)]
pub struct Call {
    /// `esp` in front of the call, from its value at the entry of the function.
    pub sp: i64,
    /// How many places of the stack its arguments have, when that is known.
    pub count: Option<usize>,
    /// How many of them the code has filled, from the first one on.
    pub filled: usize,
}

/// What stands between an instruction that passes a value and the call.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Crossed {
    /// The way to another block.
    pub block: bool,
    /// A call or a store: a load would find something else.
    pub memory: bool,
    /// The places on the stack that get another value.
    pub stack: Vec<i64>,
    /// One of them is no argument of the same call: a load through a pointer can find something else.
    pub local: bool,
}

#[derive(Debug, Default)]
pub struct Passed {
    /// The calls, by address.
    calls: HashMap<u64, Call>,
    /// The instructions that pass a value: its place, and what stands in front of the call.
    writers: HashMap<u64, (i64, Crossed)>,
    /// The instructions that pass a part of a number which other code stores as a whole for the same call, and where
    /// that starts.
    parts: HashMap<u64, i64>,
    numbers: BTreeMap<i64, &'static str>,
    /// What the calls in a block take from the blocks before it, by the places.
    entry: HashMap<u64, BTreeMap<i64, Left>>,
}

/// A value that another block has left on the stack for a call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Left {
    Constant(u64),
    /// The start of a number of this type, which every way stores there.
    Number(&'static str),
    /// More of the number in front of it.
    More,
    /// A part of the number that starts here, which some ways store in parts.
    Part(i64),
    Bits,
}

/// Where the number starts that the instruction `at` stores, when it has more than one place, and its type.
fn number(track: &Track, code: Code<'_>, at: usize) -> Option<(i64, &'static str)> {
    let ins = &code.insns[at];
    let ty = crate::fpu::lift::memory_type(ins.memory_size()).filter(|ty| ty.starts_with('f'))?;
    let (start, _) = stored(track, at, ins).filter(|_| crate::stack_args::places(ty) > 1)?;
    Some((start, ty))
}

/// What the instructions `writers` leave at `place`.
fn left(track: &Track, code: Code<'_>, writers: &BTreeSet<usize>, place: i64) -> Left {
    let numbers: Vec<_> = writers.iter().map(|&at| number(track, code, at)).collect();
    if let Some(&(start, ty)) = numbers.iter().flatten().next() {
        return match numbers.iter().all(|number| *number == Some((start, ty))) {
            true if start == place => Left::Number(ty),
            true => Left::More,
            false => Left::Part(start),
        };
    }
    let mut writers = writers.iter().map(|&at| &code.insns[at]);
    let only = writers.next().filter(|_| writers.next().is_none()).filter(|ins| ins.mnemonic() == Mnemonic::Push);
    let constant = only.and_then(|ins| crate::scan::immediates(ins).next());
    let cut = |value: u64| if crate::abi::ptr() == 4 { value & 0xffff_ffff } else { value };
    constant.map_or(Left::Bits, |value| Left::Constant(cut(value)))
}

/// Which instructions can have put the value at each place of the stack.
type Places = BTreeMap<i64, BTreeSet<usize>>;

/// How many places of the stack the arguments of the call `ins` have; `next` is the instruction behind it, and `known`
/// tells what is read of a function of the image.
fn count(image: &Image, ins: &Instruction, next: Option<&Instruction>, known: Known<'_>) -> Option<usize> {
    let target = call_target(image, ins);
    let import = target.and_then(|at| crate::pe::thunks::thunk_import(image, at));
    let callee = target.filter(|_| import.is_none()).and_then(|at| image.function_at(at).filter(|f| f.start == at));
    if let Some(count) = callee.and_then(|callee| known(&callee)) {
        return Some(count);
    }
    if crate::abi::ptr() == 8 {
        return None;
    }
    let pops = next.filter(|next| next.mnemonic() == Mnemonic::Add && next.op0_register() == Register::ESP);
    if let Some(bytes) = pops.and_then(|next| crate::scan::immediates(next).next()) {
        return usize::try_from(bytes / 4).ok();
    }
    let slot = (ins.op0_kind() == OpKind::Memory).then(|| image.slot(crate::scan::memory_address(ins)?)).flatten();
    let named = match slot {
        Some(Slot::Import(name)) => Some(name),
        _ => None,
    };
    let import = import.or(named)?;
    // The table counts registers: a number in floating point has none, and one of 64 bits takes one there.
    let counts = crate::sig::xmm::import_float_sig(import).is_none() && !import.contains("64");
    crate::import_arity::import_arity(import).filter(|_| counts)
}

/// The place that `ins` writes on the stack, and how many bytes.
fn stored(track: &Track, at: usize, ins: &Instruction) -> Option<(i64, i64)> {
    let reads = matches!(ins.mnemonic(), Mnemonic::Cmp | Mnemonic::Test | Mnemonic::Push | Mnemonic::Bt);
    if ins.op0_kind() != OpKind::Memory || reads || ins.memory_index() != Register::None {
        return None;
    }
    Some((track.place(at, ins)?, i64::try_from(ins.memory_size().size()).ok()?))
}

/// Names the variable at a place: with the type of the number that starts there, or where the number starts that the
/// place is a part of.
type Name<'a> = dyn Fn(i64, Option<&str>, Option<i64>) -> String + 'a;

/// How many places of the stack a function takes.
pub type Known<'a> = &'a dyn Fn(&std::ops::Range<u64>) -> Option<usize>;

/// How many places of the stack `callee` takes, when that is a number: with the address of an argument it finds a
/// record, or looks for more behind it as `printf` does.
pub fn taken_by(image: &Image, callee: &std::ops::Range<u64>, sig: &crate::sig::FnSig) -> Option<usize> {
    sig.stack.taken.is_empty().then(|| super::conv::stack_arg_count(image, callee, sig))
}

struct Walk<'a> {
    image: &'a Image,
    code: Code<'a>,
    track: &'a Track,
    saves: &'a std::collections::HashSet<u64>,
    counts: HashMap<usize, Option<usize>>,
    /// The places that the function reads again behind each call with an unknown number of arguments.
    read: HashMap<usize, BTreeSet<i64>>,
}

impl Walk<'_> {
    /// What stands on the stack behind the instruction `at`; `taken` gets the arguments of a call.
    fn step(&self, at: usize, places: &mut Places, taken: &mut dyn FnMut(usize, &BTreeSet<usize>)) {
        let ins = &self.code.insns[at];
        let unit = crate::abi::ptr();
        let step = usize::try_from(unit).unwrap_or(4);
        let Some(sp) = self.track.at(at) else {
            places.clear();
            return;
        };
        if ins.mnemonic() == Mnemonic::Push {
            places.insert(sp - unit, BTreeSet::from([at]));
            if self.saves.contains(&ins.ip()) {
                places.remove(&(sp - unit));
            }
            return;
        }
        if let Some((place, size)) = stored(self.track, at, ins) {
            // A byte or two in the middle of a value leave neither the old one nor a new one.
            places.retain(|&known, _| known + unit <= place || known >= place + size);
            for part in (place..place + size).step_by(step).filter(|_| size >= 4) {
                places.insert(part, BTreeSet::from([at]));
            }
        }
        if let Some(count) = self.counts.get(&at) {
            let block = self.code.starts.partition_point(|&start| start <= ins.ip()).saturating_sub(1);
            let first = self.code.block(block).start;
            let before = (first..at).rev().find(|index| self.counts.contains_key(index)).map_or(first, |call| call + 1);
            for index in 0..count.unwrap_or(usize::MAX) {
                let place = sp + unit * i64::try_from(index).unwrap_or(0);
                // An unknown callee takes what the code has just put there and does not read again.
                let near = |writers: &BTreeSet<usize>| {
                    !self.read.get(&at).is_some_and(|read| read.contains(&place))
                        && writers.iter().all(|&writer| (before..at).contains(&writer))
                };
                let Some(writers) = places.get(&place).filter(|writers| count.is_some() || near(writers)) else {
                    break;
                };
                taken(index, writers);
                places.remove(&place);
            }
        }
        let (behind, _) = crate::stack_pointer::step(self.image, ins, Some(sp), self.track.frame());
        if let Some(behind) = behind.filter(|&behind| behind > sp) {
            places.retain(|&place, _| place >= behind);
        }
    }

    /// What stands on the stack at the start of each block, on every way to it.
    fn entries(&self) -> Vec<Option<Places>> {
        let mut entries: Vec<Option<Places>> = vec![None; self.code.starts.len()];
        entries[0] = Some(Places::new());
        let mut work = vec![0];
        while let Some(block) = work.pop() {
            let Some(mut places) = entries[block].clone() else { continue };
            for at in self.code.block(block) {
                self.step(at, &mut places, &mut |_, _| ());
            }
            for next in self.code.successors(block) {
                let both = |known: &Places| {
                    let both = known.iter().filter_map(|(place, writers)| {
                        Some((*place, writers.union(places.get(place)?).copied().collect()))
                    });
                    both.collect()
                };
                let met = entries[next].as_ref().map_or_else(|| places.clone(), both);
                if entries[next].as_ref() != Some(&met) {
                    entries[next] = Some(met);
                    work.push(next);
                }
            }
        }
        entries
    }
}

/// A place on the stack that an instruction names, with its size, and whether it reads what stands there.
type Use = (i64, i64, bool);

/// What the instructions of the function do with places on the stack, by their numbers.
fn uses(code: Code<'_>, track: &Track) -> BTreeMap<usize, Use> {
    let mut factory = iced_x86::InstructionInfoFactory::new();
    let mut found = BTreeMap::new();
    for (at, ins) in code.insns.iter().enumerate() {
        if ins.mnemonic() == Mnemonic::Push
            && let Some(sp) = track.at(at)
        {
            found.insert(at, (sp - crate::abi::ptr(), crate::abi::ptr(), false));
        }
        // `pop ecx` takes the arguments of a call away.
        let skipped = matches!(ins.mnemonic(), Mnemonic::Pop | Mnemonic::Lea | Mnemonic::Push);
        if skipped || ins.memory_index() != Register::None {
            continue;
        }
        let Some(place) = track.place(at, ins) else { continue };
        let writes = |access| matches!(access, iced_x86::OpAccess::Write | iced_x86::OpAccess::CondWrite);
        let mut used = factory.info(ins).used_memory().iter().filter(|memory| memory.base() == ins.memory_base());
        let reads = used.any(|memory| !writes(memory.access()));
        found.insert(at, (place, i64::try_from(ins.memory_size().size()).unwrap_or(4).max(1), reads));
    }
    found
}

/// The places above `esp` at the call `at` that some code behind it reads before it writes them: what stands there is
/// a value of the function, and no argument, which would belong to the callee.
fn read_again(code: Code<'_>, track: &Track, uses: &BTreeMap<usize, Use>, at: usize) -> BTreeSet<i64> {
    /// How many blocks behind the call are looked at.
    const MOST: usize = 128;
    let mut found = BTreeSet::new();
    let Some(sp) = track.at(at) else { return found };
    let unit = crate::abi::ptr();
    let start = code.starts.partition_point(|&start| start <= code.insns[at].ip()).saturating_sub(1);
    // The places that are written on every way to a block.
    let mut entered: BTreeMap<usize, BTreeSet<i64>> = BTreeMap::new();
    let mut open = vec![(start, at + 1, BTreeSet::new())];
    let mut looked = 0;
    while let Some((block, from, mut written)) = open.pop().filter(|_| looked < MOST) {
        looked += 1;
        let end = code.block(block).end;
        for (_, &(place, size, reads)) in uses.range(from.min(end)..end) {
            let first = sp + (place - sp).div_euclid(unit) * unit;
            let slots = (first..place + size).step_by(usize::try_from(unit).unwrap_or(4)).filter(|&slot| slot >= sp);
            for slot in slots {
                let whole = place <= slot && place + size >= slot + unit;
                if reads && !written.contains(&slot) {
                    found.insert(slot);
                } else if !reads && whole {
                    written.insert(slot);
                }
            }
        }
        for next in code.successors(block) {
            let both = entered.get(&next).map_or_else(|| written.clone(), |known| known & &written);
            if entered.get(&next) != Some(&both) {
                entered.insert(next, both.clone());
                open.push((next, code.block(next).start, both));
            }
        }
    }
    found
}

/// What the instructions of `between` can change; `passes` says which of them put another argument there.
fn crossed(between: &[Instruction], track: &Track, first: usize, passes: &dyn Fn(usize) -> bool) -> Crossed {
    let mut found = Crossed::default();
    for (at, ins) in (first..).zip(between) {
        let calls = matches!(ins.flow_control(), FlowControl::Call | FlowControl::IndirectCall);
        let reads = matches!(ins.mnemonic(), Mnemonic::Cmp | Mnemonic::Test | Mnemonic::Push | Mnemonic::Bt);
        let stores = ins.op_count() > 0 && ins.op0_kind() != OpKind::Register && ins.memory_size().size() > 0 && !reads;
        if let Some((place, size)) = stored(track, at, ins) {
            found.stack.extend((place..place + size.max(1)).step_by(4));
            found.local |= !passes(at);
        } else if calls || stores {
            found.memory = true;
        }
    }
    found
}

impl Passed {
    /// Follows the arguments through the function with the code `code`; `saves` are the pushes that keep registers.
    pub fn read(
        image: &Image,
        code: Code<'_>,
        track: &Track,
        saves: &std::collections::HashSet<u64>,
        known: Known<'_>,
    ) -> Self {
        let mut found = Self::default();
        // Of 64-bit code only the pushes count: what it stores has the name of its place anyway (`crate::outgoing`).
        let unit = crate::abi::ptr();
        let pushes = |ins: &Instruction| ins.mnemonic() == Mnemonic::Push && !saves.contains(&ins.ip());
        let relevant = unit == 4 || crate::abi::shadow() == 0 && code.insns.iter().any(pushes);
        if !relevant || code.starts.is_empty() {
            return found;
        }
        let calls = |ins: &Instruction| matches!(ins.flow_control(), FlowControl::Call | FlowControl::IndirectCall);
        let counts: HashMap<usize, Option<usize>> = (code.insns.iter().enumerate())
            .filter(|(_, ins)| calls(ins))
            .map(|(at, ins)| (at, count(image, ins, code.insns.get(at + 1), known)))
            .collect();
        if counts.is_empty() {
            return found;
        }
        let mut read = HashMap::new();
        if counts.values().any(Option::is_none) {
            let uses = uses(code, track);
            let unknown = counts.iter().filter(|(_, count)| count.is_none()).map(|(&at, _)| at);
            read.extend(unknown.map(|at| (at, read_again(code, track, &uses, at))));
        }
        let walk = Walk { image, code, track, saves, counts, read };
        for (block, places) in walk.entries().into_iter().enumerate() {
            let Some(mut places) = places else { continue };
            let range = code.block(block);
            for at in range.clone() {
                let ip = code.insns[at].ip();
                let mut filled = 0;
                let sp = track.at(at).unwrap_or(0);
                let mut taken: Vec<(usize, BTreeSet<usize>)> = Vec::new();
                walk.step(at, &mut places, &mut |index, writers| taken.push((index, writers.clone())));
                let passes = |writer: usize| taken.iter().any(|(_, writers)| writers.contains(&writer));
                for (index, writers) in &taken {
                    filled = index + 1;
                    let place = sp + unit * i64::try_from(*index).unwrap_or(0);
                    if unit == 8 && !writers.iter().any(|&writer| code.insns[writer].mnemonic() == Mnemonic::Push) {
                        continue;
                    }
                    let near = |writer: usize| range.contains(&writer) && writer < at;
                    for &writer in writers {
                        let ins = &code.insns[writer];
                        let start = if ins.mnemonic() == Mnemonic::Push { place } else { i64::MIN };
                        let (_, known) = found.writers.entry(ins.ip()).or_insert_with(|| (start, Crossed::default()));
                        if near(writer) {
                            let way = crossed(&code.insns[writer + 1..at], track, writer + 1, &passes);
                            known.memory |= way.memory;
                            known.local |= way.local;
                            known.stack.extend(way.stack);
                        } else {
                            known.block = true;
                        }
                    }
                    if !writers.iter().all(|&writer| near(writer)) {
                        let left = left(track, code, writers, place);
                        if let Left::Part(start) = left {
                            found.numbers.extend(writers.iter().filter_map(|&at| number(track, code, at)));
                            let others = writers.iter().filter(|&&at| number(track, code, at).is_none());
                            found.parts.extend(others.map(|&at| (code.insns[at].ip(), start)));
                        }
                        found.entry.entry(code.starts[block]).or_default().insert(place, left);
                    }
                }
                if let Some(&count) = walk.counts.get(&at).filter(|_| track.at(at).is_some()) {
                    found.calls.insert(ip, Call { sp, count, filled });
                }
            }
        }
        found
    }

    /// Whether a call takes the value that the instruction at `ip` puts on the stack.
    pub fn passes(&self, ip: u64) -> bool {
        self.writers.contains_key(&ip)
    }

    /// The call at `ip`.
    pub fn call(&self, ip: u64) -> Option<Call> {
        self.calls.get(&ip).copied()
    }

    /// Where the number starts that the instruction at `ip` passes a part of, when other code stores it as a whole.
    pub fn number_of(&self, ip: u64) -> Option<i64> {
        self.parts.get(&ip).copied()
    }

    /// The values that the calls of the block at `start` take from the blocks before it, by their places; `name`
    /// gives the variable at a place, as a number when it has the type of one.
    pub fn at_entry(&self, start: u64, name: &Name<'_>) -> BTreeMap<i64, String> {
        let text = |place: i64, left: Left| match left {
            Left::Constant(value) => crate::expr::num(value),
            Left::Number(ty) => name(place, Some(ty), None),
            Left::More => String::new(),
            Left::Part(start) => name(place, None, Some(start)),
            Left::Bits => name(place, None, None),
        };
        self.entry.get(&start).into_iter().flatten().map(|(&place, &value)| (place, text(place, value))).collect()
    }

    /// The place of the push at `ip`, and what stands between the instruction there, which passes a value, and the
    /// call.
    pub fn writer(&self, ip: u64) -> Option<&(i64, Crossed)> {
        self.writers.get(&ip)
    }

    /// The numbers that some code stores in parts for a call, with their types.
    pub fn numbers(&self) -> impl Iterator<Item = (i64, &'static str)> {
        self.numbers.iter().map(|(&start, &ty)| (start, ty))
    }

    /// The places of the pushes whose values can get a name.
    pub fn named(&self) -> impl Iterator<Item = i64> {
        let named = |(place, crossed): &&(i64, Crossed)| *place > i64::MIN && *crossed != Crossed::default();
        self.writers.values().filter(named).map(|(place, _)| *place)
    }

    /// The slots for the pushes whose values can get a name.
    pub fn slots(&self, frame_sp: i64) -> impl Iterator<Item = StackSlot> {
        self.named().map(move |place| {
            let mut slot = StackSlot::at(place - frame_sp);
            slot.max_width = if crate::abi::ptr() == 4 { 4 } else { 8 };
            slot
        })
    }
}
