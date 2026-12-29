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
struct Crossed {
    /// The way to another block.
    block: bool,
    /// A call or a store: a load would find something else.
    memory: bool,
    /// The places on the stack that get another value.
    stack: Vec<i64>,
}

#[derive(Debug, Default)]
pub struct Passed {
    /// The calls, by address.
    calls: HashMap<u64, Call>,
    /// The instructions that pass a value: its place, and what stands in front of the call.
    writers: HashMap<u64, (i64, Crossed)>,
    /// What the calls in a block take from the blocks before it: the places, and the values that are constants.
    entry: HashMap<u64, BTreeMap<i64, Option<u32>>>,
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
}

impl Walk<'_> {
    /// What stands on the stack behind the instruction `at`; `taken` gets the arguments of a call.
    fn step(&self, at: usize, places: &mut Places, taken: &mut dyn FnMut(usize, &BTreeSet<usize>)) {
        let ins = &self.code.insns[at];
        let Some(sp) = self.track.at(at) else {
            places.clear();
            return;
        };
        if ins.mnemonic() == Mnemonic::Push {
            places.insert(sp - 4, BTreeSet::from([at]));
            if self.saves.contains(&ins.ip()) {
                places.remove(&(sp - 4));
            }
            return;
        }
        if let Some((place, size)) = stored(self.track, at, ins) {
            // A byte or two in the middle of a value leave neither the old one nor a new one.
            places.retain(|&known, _| known + 4 <= place || known >= place + size);
            for part in (place..place + size).step_by(4).filter(|_| size >= 4) {
                places.insert(part, BTreeSet::from([at]));
            }
        }
        if let Some(count) = self.counts.get(&at) {
            let block = self.code.starts.partition_point(|&start| start <= ins.ip()).saturating_sub(1);
            let first = self.code.block(block).start;
            let before = (first..at).rev().find(|index| self.counts.contains_key(index)).map_or(first, |call| call + 1);
            for index in 0..count.unwrap_or(usize::MAX) {
                let place = sp + 4 * i64::try_from(index).unwrap_or(0);
                // An unknown callee takes what the code has just put there.
                let near = |writers: &BTreeSet<usize>| writers.iter().all(|&writer| (before..at).contains(&writer));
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

/// What the instructions of `between` can change.
fn crossed(between: &[Instruction], track: &Track, first: usize) -> Crossed {
    let mut found = Crossed::default();
    for (at, ins) in (first..).zip(between) {
        let calls = matches!(ins.flow_control(), FlowControl::Call | FlowControl::IndirectCall);
        let reads = matches!(ins.mnemonic(), Mnemonic::Cmp | Mnemonic::Test | Mnemonic::Push | Mnemonic::Bt);
        let stores = ins.op_count() > 0 && ins.op0_kind() != OpKind::Register && ins.memory_size().size() > 0 && !reads;
        if let Some((place, size)) = stored(track, at, ins) {
            found.stack.extend((place..place + size.max(1)).step_by(4));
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
        if !image.metadata.i386 || code.starts.is_empty() {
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
        let walk = Walk { image, code, track, saves, counts };
        for (block, places) in walk.entries().into_iter().enumerate() {
            let Some(mut places) = places else { continue };
            let range = code.block(block);
            for at in range.clone() {
                let ip = code.insns[at].ip();
                let mut filled = 0;
                let sp = track.at(at).unwrap_or(0);
                walk.step(at, &mut places, &mut |index, writers| {
                    filled = index + 1;
                    let place = sp + 4 * i64::try_from(index).unwrap_or(0);
                    let near = |writer: usize| range.contains(&writer) && writer < at;
                    for &writer in writers {
                        let ins = &code.insns[writer];
                        let start = if ins.mnemonic() == Mnemonic::Push { place } else { i64::MIN };
                        let (_, known) = found.writers.entry(ins.ip()).or_insert_with(|| (start, Crossed::default()));
                        if near(writer) {
                            let way = crossed(&code.insns[writer + 1..at], track, writer + 1);
                            known.memory |= way.memory;
                            known.stack.extend(way.stack);
                        } else {
                            known.block = true;
                        }
                    }
                    if !writers.iter().all(|&writer| near(writer)) {
                        let mut writers = writers.iter().map(|&writer| &code.insns[writer]);
                        let constant = writers.next().filter(|_| writers.next().is_none());
                        let constant = constant.filter(|ins| ins.mnemonic() == Mnemonic::Push);
                        let constant = constant.and_then(|ins| crate::scan::immediates(ins).next());
                        let constant = constant.map(|value| (value & 0xffff_ffff) as u32);
                        found.entry.entry(code.starts[block]).or_default().insert(place, constant);
                    }
                });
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

    /// The values that the calls of the block at `start` take from the blocks before it, by their places;
    /// `frame_sp` is `esp` behind the prologue.
    pub fn at_entry(&self, start: u64, frame_sp: i64) -> BTreeMap<i64, String> {
        let text = |place: i64, constant: Option<u32>| {
            constant.map_or_else(|| crate::expr::stack_name(place - frame_sp), |value| crate::expr::num(value.into()))
        };
        self.entry.get(&start).into_iter().flatten().map(|(&place, &value)| (place, text(place, value))).collect()
    }

    /// The place of the push at `ip` when `text`, the value that it passes, has to be read there and not at the call.
    /// `local` gives the place on the stack of a variable.
    pub fn named(&self, ip: u64, text: &str, local: &dyn Fn(&str) -> Option<i64>) -> Option<i64> {
        let (place, crossed) = self.writers.get(&ip)?;
        let changed = local(text).is_some_and(|at| crossed.stack.contains(&at));
        let loads = !crate::outgoing::is_simple(text) && (crossed.memory || !crossed.stack.is_empty());
        (crossed.block || changed || loads).then_some(*place)
    }

    /// The slots for the pushes whose values can get a name.
    pub fn slots(&self, frame_sp: i64) -> impl Iterator<Item = StackSlot> {
        let named =
            self.writers.values().filter(|(place, crossed)| *place > i64::MIN && *crossed != Crossed::default());
        named.map(move |(place, _)| {
            let mut slot = StackSlot::at(place - frame_sp);
            slot.max_width = 4;
            slot
        })
    }
}
