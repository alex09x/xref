/*
 * XRef — the arguments of a function that its caller leaves on the stack (#495, #496, #497)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! The stack arguments of a function: which of them an instruction reads, which part of it, and how that
//! part prints. They stand above the return address, and on Windows x64 above the 32 bytes behind it
//! that belong to the four register arguments, with or without a frame.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ops::Range;

use iced_x86::{Instruction, InstructionInfoFactory, MemorySize, Mnemonic, OpAccess, Register};

use crate::image::Image;
use crate::prologue::Prologue;
use crate::stack_pointer::{Code, Track};

/// How many stack arguments are told apart: a record passed by value takes one for each 8 bytes.
const MOST: i64 = 64;

/// A place inside a stack argument: which one, counted from 0, and how many bytes into it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Place {
    pub index: usize,
    pub inside: i64,
    /// The function reads only this many bytes of the argument, always from its start: the name stands
    /// for them.
    pub whole: bool,
}

impl Place {
    /// The stack argument at the distance `from_entry` from `rsp` at the entry.
    fn at(from_entry: i64) -> Option<Self> {
        let ptr = crate::abi::ptr();
        let above = from_entry - ptr - i64::try_from(crate::abi::shadow()).unwrap_or(0);
        let index = usize::try_from(above.div_euclid(ptr)).ok()?;
        (above < MOST * ptr).then_some(Self { index, inside: above.rem_euclid(ptr), whole: false })
    }

    /// The distance of the place from `rsp` at the entry.
    pub fn offset(self) -> i64 {
        let ptr = crate::abi::ptr();
        let index = i64::try_from(self.index).unwrap_or(0);
        ptr + i64::try_from(crate::abi::shadow()).unwrap_or(0) + index * ptr + self.inside
    }
}

/// The stack arguments that a function reads before it writes them.
#[derive(Clone, Debug, Default)]
pub struct StackArgs {
    pub places: HashMap<u64, Place>,
    /// The type of each argument.
    pub types: BTreeMap<usize, &'static str>,
    /// The arguments of which the function only takes the address: a record, or the first of the
    /// arguments that a function with a variable number of them (`printf`) looks for on the stack.
    pub taken: BTreeSet<usize>,
    /// Every place that an instruction names, with those of arguments that are only stored to, and how
    /// many bytes it reads or writes there.
    seen: Vec<(u64, Place, usize)>,
    /// For each block, the bytes of the arguments that the function has replaced on every way to its end.
    replaced: Vec<Bytes>,
}

/// The bytes that an instruction reads of an argument: where they start, how many they are (none for an
/// address) and their type.
type Part = (i64, i64, Option<&'static str>);

/// What `ins` does with its memory operand: whether it only writes it.
fn only_writes(factory: &mut InstructionInfoFactory, ins: &Instruction) -> bool {
    let info = factory.info(ins);
    let mut on_stack = info.used_memory().iter().filter(|memory| memory.base() == ins.memory_base());
    on_stack.next().is_some_and(|memory| matches!(memory.access(), OpAccess::Write | OpAccess::CondWrite))
}

fn scalar(size: MemorySize) -> Option<&'static str> {
    match (size, size.size()) {
        (MemorySize::Float64, _) => Some("f64"),
        (MemorySize::Float32, _) => Some("f32"),
        (_, 1) => Some("u8"),
        (_, 2) => Some("u16"),
        (_, 4) => Some("u32"),
        _ => None,
    }
}

/// The type of an argument that is read as a whole.
fn whole_type() -> &'static str {
    if crate::abi::ptr() == 4 { "unk32" } else { "unk64" }
}

/// How many bytes the type `ty` has.
fn bytes(ty: &str) -> usize {
    ty.trim_start_matches(char::is_alphabetic).parse().map_or(8, |bits: usize| bits / 8)
}

/// An instruction that names a stack argument.
struct Access {
    place: Place,
    /// How many bytes it reads or writes, 0 when it takes the address.
    size: usize,
    stores: bool,
}

/// Bytes of the stack arguments, by their distance from the first one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Bytes([u64; 8]);

impl Bytes {
    fn of(access: &Access) -> impl Iterator<Item = usize> {
        let ptr = usize::try_from(crate::abi::ptr()).unwrap_or(8);
        let first = access.place.index * ptr + usize::try_from(access.place.inside).unwrap_or(0);
        first..first + access.size.max(1)
    }

    fn add(&mut self, access: &Access) {
        Self::of(access).filter(|&byte| byte < 512).for_each(|byte| self.0[byte / 64] |= 1 << (byte % 64));
    }

    fn has_all(&self, mut bytes: impl Iterator<Item = usize>) -> bool {
        bytes.all(|byte| byte < 512 && self.0[byte / 64] & (1 << (byte % 64)) != 0)
    }

    /// Whether all bytes of `access` are here.
    fn has(&self, access: &Access) -> bool {
        self.has_all(Self::of(access))
    }

    /// Whether all that a function reads of an argument of the type `ty` is here.
    fn has_argument(&self, index: usize, ty: &str) -> bool {
        let start = index * usize::try_from(crate::abi::ptr()).unwrap_or(8);
        self.has_all(start..start + bytes(ty))
    }

    fn common(self, other: Self) -> Self {
        Self(std::array::from_fn(|at| self.0[at] & other.0[at]))
    }
}

/// For each block that can run, the bytes of the arguments that the function has replaced on every way to
/// it.
fn overwritten(code: Code<'_>, accesses: &BTreeMap<usize, Access>) -> Vec<Option<Bytes>> {
    let mut entry: Vec<Option<Bytes>> = vec![None; code.starts.len()];
    if !accesses.values().any(|access| access.stores) || entry.is_empty() {
        return entry;
    }
    entry[0] = Some(Bytes::default());
    let mut queue = vec![0];
    while let Some(block) = queue.pop() {
        let mut gone = entry[block].unwrap_or_default();
        let stores = accesses.range(code.block(block)).filter(|(_, access)| access.stores);
        stores.for_each(|(_, access)| gone.add(access));
        for next in code.successors(block) {
            let both = entry[next].map_or(gone, |known| known.common(gone));
            if entry[next] != Some(both) {
                entry[next] = Some(both);
                queue.push(next);
            }
        }
    }
    entry
}

impl StackArgs {
    pub fn read(image: &Image, code: Code<'_>, function: &Range<u64>, prologue: &Prologue) -> Self {
        let ptr = crate::abi::ptr();
        let near = |ins: &Instruction| match ins.memory_base().full_register() {
            Register::RSP => true,
            Register::RBP => prologue.rbp_sp.is_some() && crate::stack_pointer::displacement(ins) >= ptr,
            _ => false,
        };
        let used: Vec<usize> = (0..code.insns.len()).filter(|&index| near(&code.insns[index])).collect();
        if used.is_empty() {
            return Self::default();
        }
        let track = Track::new(image, code, prologue);
        if prologue.frame_sp == 0 && prologue.rbp_sp.is_none() && !track.balanced(image, code, function) {
            return Self::default();
        }
        let mut factory = InstructionInfoFactory::new();
        let mut accesses: BTreeMap<usize, Access> = BTreeMap::new();
        for index in used {
            let ins = &code.insns[index];
            let Some(place) = track.place(index, ins).and_then(Place::at) else { continue };
            // `pop [rsp+N]` counts from `rsp` after the pop.
            if prologue.saves.contains(&ins.ip()) || ins.mnemonic() == Mnemonic::Pop {
                continue;
            }
            let address = ins.mnemonic() == Mnemonic::Lea || ins.memory_index() != Register::None;
            let size = if address { 0 } else { ins.memory_size().size() };
            let stores = !address && only_writes(&mut factory, ins);
            accesses.insert(index, Access { place, size, stores });
        }
        let entry = overwritten(code, &accesses);
        let mut parts: BTreeMap<usize, BTreeSet<Part>> = BTreeMap::new();
        let mut replaced = Vec::with_capacity(entry.len());
        for (block, entry) in entry.into_iter().enumerate() {
            let mut gone = entry.unwrap_or_default();
            for index in code.block(block) {
                let Some(access) = accesses.get(&index) else { continue };
                let Access { place, size, stores } = *access;
                let size = i64::try_from(size).unwrap_or(0);
                let last = place.index + usize::try_from((place.inside + size - 1).max(0) / ptr).unwrap_or(0);
                if stores {
                    gone.add(access);
                } else if !gone.has(access) {
                    let part = if last > place.index {
                        (0, 0, None)
                    } else {
                        (place.inside, size, scalar(code.insns[index].memory_size()))
                    };
                    for argument in place.index..=last {
                        parts.entry(argument).or_default().insert(part);
                    }
                }
            }
            replaced.push(gone);
        }
        let seen = |(&index, access): (&usize, &Access)| (code.insns[index].ip(), access.place, access.size);
        let seen = accesses.iter().map(seen).collect();
        let whole = whole_type();
        let only_address = |parts: &BTreeSet<Part>| parts.iter().all(|&(_, size, _)| size == 0);
        let taken = parts.iter().filter(|(_, parts)| only_address(parts)).map(|(&argument, _)| argument).collect();
        let mut types = BTreeMap::new();
        for (&argument, parts) in &parts {
            let mut parts = parts.iter();
            let only = parts.next().filter(|_| parts.next().is_none()).filter(|&&(at, size, _)| at == 0 && size > 0);
            let ty = only.and_then(|&(_, size, ty)| ty.filter(|ty| size < ptr || *ty == "f64"));
            types.insert(argument, ty.unwrap_or(whole));
        }
        let mut args = Self { types, taken, seen, replaced, ..Self::default() };
        for argument in args.indexes() {
            args.name_places(argument);
        }
        args
    }

    /// Adds the arguments that the function leaves where they are for the one that `block` jumps to.
    pub fn pass_on(&mut self, block: usize, callee: &BTreeMap<usize, &'static str>) {
        let replaced = self.replaced.get(block).copied().unwrap_or_default();
        for (index, ty) in callee.iter().filter(|&(&index, ty)| !replaced.has_argument(index, ty)) {
            if !self.types.contains_key(index) {
                self.types.insert(*index, ty);
                self.name_places(*index);
            }
        }
    }

    /// Each instruction that names a place of `argument` prints the argument.
    fn name_places(&mut self, argument: usize) {
        let small = self.types.get(&argument).filter(|ty| **ty != whole_type()).map(|ty| bytes(ty));
        let named = self.seen.iter().filter(|(_, place, _)| place.index == argument);
        let whole = |size: usize| small.is_some_and(|bytes| size == 0 || size >= bytes);
        self.places.extend(named.map(|&(ip, place, size)| (ip, Place { whole: whole(size), ..place })));
    }

    /// How many bytes the function reads of `argument`.
    pub fn size(&self, argument: usize) -> i64 {
        self.types.get(&argument).map_or(0, |ty| i64::try_from(bytes(ty)).unwrap_or(0))
    }

    /// The numbers of the arguments, counted from 0.
    pub fn indexes(&self) -> Vec<usize> {
        self.types.keys().copied().collect()
    }
}

/// The address of `place` in the argument `name`.
pub fn address(name: &str, place: Place) -> String {
    if place.inside == 0 { format!("&{name}") } else { format!("&{name} + {}", place.inside) }
}

/// The argument `name` as the variable that `ins` stores to: the bytes of a part have no name in C.
pub fn stored(ins: &Instruction, name: &str, place: Place, ty: &str) -> String {
    let size = i64::try_from(ins.memory_size().size()).unwrap_or(0);
    if place.inside == 0 && (place.whole || size == crate::abi::ptr()) {
        return name.to_owned();
    }
    part_in_memory(name, place, ty)
}

fn part_in_memory(name: &str, place: Place, ty: &str) -> String {
    let address = address(name, place);
    if place.inside == 0 { format!("*({ty} *){address}") } else { format!("*({ty} *)({address})") }
}

/// What `ins` reads at `place` of the argument `name`, `ty` being the type of the read.
pub fn read(ins: &Instruction, name: &str, place: Place, ty: &str) -> String {
    let (ptr, size) = (crate::abi::ptr(), i64::try_from(ins.memory_size().size()).unwrap_or(0));
    let signed = ty.starts_with('i');
    if place.inside == 0 && (size == ptr || (place.whole && !signed)) {
        return name.to_owned();
    }
    // A part that reaches into the next argument, or a number in floating point, has no shift.
    if place.inside + size > ptr || matches!(ins.memory_size(), MemorySize::Float32 | MemorySize::Float64) {
        return part_in_memory(name, place, ty);
    }
    if place.inside == 0 { format!("({ty}){name}") } else { format!("({ty})({name} >> {})", place.inside * 8) }
}
