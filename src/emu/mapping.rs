/*
 * XRef — The image mapping shared by every case of `run`
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! The loadable segments of the image at their virtual addresses: read-only ones read in place,
//! the others copied once with their zero-filled tail (`.bss`), relative relocations applied and
//! every imported slot holding a synthetic address that names its import.

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::HashMap;
use std::error::Error;
use std::ops::Range;

use iced_x86::{Decoder, DecoderOptions, FlowControl, Instruction, Mnemonic};
use object::{Object, ObjectSegment, SegmentFlags};

use super::exec::SENTINEL;
use super::filled::{self, Filled};
use super::memory::{STACK_SIZE, STACK_TOP};
use crate::image::Image;

/// Synthetic addresses of imported symbols: slot `i` of the import list holds `IMPORT_BASE + 16 * i`.
pub const IMPORT_BASE: u64 = 0xffff_f000_0000_0000;
/// A function longer than this is not read to see whether it can return.
const MAX_NO_RETURN_BODY: u64 = 0x1_0000;
/// How far into a segment's zero-filled tail a relocated slot may lie: the copy of the segment is
/// allocated up to its last such slot.
const MAX_PATCHED_TAIL: u64 = 64 << 20;

/// The length of the owned copy of a segment with `file_size` bytes in the file, `memory_size`
/// in memory, and its last patched slot ending at `patched_end`.
pub fn owned_len(file_size: u64, memory_size: u64, patched_end: u64) -> Result<usize, String> {
    // A slot is 8 bytes: one that starts in the segment and ends past it cannot be filled.
    if patched_end > memory_size {
        return Err(format!("a relocated slot ends {} bytes past its segment", patched_end - memory_size));
    }
    if patched_end > file_size.saturating_add(MAX_PATCHED_TAIL) {
        return Err(format!(
            "a relocation {} bytes into the zero-filled tail of a segment (more than {MAX_PATCHED_TAIL})",
            patched_end - file_size
        ));
    }
    usize::try_from(patched_end.max(file_size)).map_err(|error| error.to_string())
}

pub struct Region<'a> {
    pub start: u64,
    /// The file bytes, relocated where needed, then zeros up to the last relocated slot in the
    /// zero-filled tail; the rest of `size` reads as zero.
    pub bytes: Cow<'a, [u8]>,
    /// How many of `bytes` the file stores: code is fetched from these only.
    pub stored: usize,
    /// The memory size of the segment, at least `bytes.len()`.
    pub size: u64,
    pub writable: bool,
    pub exec: bool,
}

impl Region<'_> {
    /// A region whose memory size is its bytes, all stored in the file, for tests.
    #[cfg(test)]
    pub fn owned(start: u64, bytes: Vec<u8>, writable: bool, exec: bool) -> Self {
        let size = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
        Self { start, stored: bytes.len(), bytes: Cow::Owned(bytes), size, writable, exec }
    }

    /// The bytes the file stores, where code is fetched from.
    pub fn file_bytes(&self) -> &[u8] {
        &self.bytes[..self.stored.min(self.bytes.len())]
    }

    pub const fn end(&self) -> u64 {
        self.start.saturating_add(self.size)
    }

    pub const fn contains(&self, addr: u64) -> bool {
        addr >= self.start && addr < self.end()
    }
}

/// The starts of the first two regions, in address order, that hold one address. An address is
/// looked up in the last region starting at or before it, so an overlap would hide the rest of
/// the longer region.
pub fn overlap(regions: &[Region<'_>]) -> Option<(u64, u64)> {
    let pair = regions.windows(2).find(|pair| pair[0].end() > pair[1].start)?;
    Some((pair[0].start, pair[1].start))
}

pub struct Mapping<'a> {
    regions: Vec<Region<'a>>,
    /// `(slot, name)` of every import, in the image's order.
    imports: Vec<(u64, String)>,
    /// The import slots in address order.
    slots: Vec<u64>,
    /// The image's function ranges in address order; empty without unwind tables.
    functions: &'a [Range<u64>],
    /// Whether the function starting at an address can never return, decided once per address.
    no_return: RefCell<HashMap<u64, bool>>,
    /// Places the loader fills with other than a symbol's address, in address order; their
    /// bytes are unknown.
    filled: Vec<Filled>,
}

const fn calls_or_traps(flow: FlowControl) -> bool {
    matches!(flow, FlowControl::Call | FlowControl::IndirectCall | FlowControl::Interrupt | FlowControl::Exception)
}

/// `(writable, executable, readable)` of a segment.
const fn protection(flags: SegmentFlags) -> (bool, bool, bool) {
    match flags {
        SegmentFlags::Elf { p_flags } => (p_flags & 2 != 0, p_flags & 1 != 0, true),
        SegmentFlags::MachO { initprot, .. } => (initprot & 2 != 0, initprot & 4 != 0, initprot != 0),
        _ => (false, false, true),
    }
}

impl<'a> Mapping<'a> {
    pub fn new(image: &'a Image) -> Result<Self, Box<dyn Error>> {
        let file = crate::image_format::parse(&image.data).map_err(|error| format!("{error}"))?;
        let filled = filled::filled(&file);
        // Such a place names a symbol as a slot does, but holds no address of it; places that
        // overlap are merged, so a relocation inside one is found by address, not by its start.
        let imports: Vec<(u64, String)> =
            image.imports.iter().filter(|(place, _)| filled::at(&filled, *place).is_none()).cloned().collect();
        let mut regions = Vec::new();
        for segment in file.segments() {
            let (writable, exec, readable) = protection(segment.flags());
            let (offset, file_size) = segment.file_range();
            if !readable || segment.size() == 0 {
                continue;
            }
            let start = segment.address();
            let file_bytes = usize::try_from(offset)
                .ok()
                .zip(usize::try_from(file_size).ok())
                .and_then(|(at, len)| image.data.get(at..at.checked_add(len)?))
                .ok_or("segment outside the file")?;
            // The zero tail (`.bss`) is not allocated: bytes past the file part read as zero and
            // a page of it is copied only when written.
            let memory_size = segment.size().max(file_size);
            let end = start.checked_add(memory_size).ok_or("segment range overflow")?;
            let patched = |place: u64| place >= start && place < end;
            let needs_copy = image.pointers.iter().any(|&(place, _)| patched(place))
                || imports.iter().any(|&(place, _)| patched(place));
            let bytes = if needs_copy {
                let relocated = image.pointers.iter().map(|&(place, _)| place);
                let slots = relocated.chain(imports.iter().map(|&(place, _)| place)).filter(|&place| patched(place));
                let patched_end = slots.map(|place| (place - start).saturating_add(8)).max().unwrap_or(0);
                let mut owned = file_bytes.to_vec();
                owned.resize(owned_len(file_size, memory_size, patched_end)?, 0);
                for &(place, target) in image.pointers.iter().filter(|(place, _)| patched(*place)) {
                    put(&mut owned, place - start, target);
                }
                for (index, (place, _)) in imports.iter().enumerate().filter(|(_, (place, _))| patched(*place)) {
                    put(&mut owned, place - start, import_address(index));
                }
                Cow::Owned(owned)
            } else {
                Cow::Borrowed(file_bytes)
            };
            regions.push(Region { start, bytes, stored: file_bytes.len(), size: memory_size, writable, exec });
        }
        regions.sort_by_key(|region| region.start);
        if let Some((first, second)) = overlap(&regions) {
            return Err(format!("the segments at {first:#x} and {second:#x} overlap").into());
        }
        // The private stack is looked up before the image, and the address a case returns to and
        // the synthetic import addresses must not be bytes of it either.
        let stack = STACK_TOP - STACK_SIZE..STACK_TOP;
        let synthetic = IMPORT_BASE..IMPORT_BASE.saturating_add(16 * imports.len() as u64);
        for region in &regions {
            let over = |range: &Range<u64>| region.start < range.end && region.end() > range.start;
            let clash = if over(&stack) {
                format!("where `run` keeps its stack ({:#x}..{:#x})", stack.start, stack.end)
            } else if region.contains(SENTINEL) || over(&synthetic) {
                "over the addresses `run` gives returns and imports".to_owned()
            } else {
                continue;
            };
            return Err(format!("the segment at {:#x} lies {clash}", region.start).into());
        }
        let mut mapping = Self::with(regions, imports, &image.functions);
        mapping.filled = filled;
        Ok(mapping)
    }

    fn with(regions: Vec<Region<'a>>, imports: Vec<(u64, String)>, functions: &'a [Range<u64>]) -> Self {
        let mut slots: Vec<u64> = imports.iter().map(|&(slot, _)| slot).collect();
        slots.sort_unstable();
        Self { regions, imports, slots, functions, no_return: RefCell::default(), filled: Vec::new() }
    }

    /// A mapping of explicit regions without function ranges, for tests.
    #[cfg(test)]
    pub fn from_regions(regions: Vec<Region<'a>>, imports: Vec<(u64, String)>) -> Self {
        Self::with(regions, imports, &[])
    }

    /// The same mapping with places the loader fills (in address order), for tests.
    #[cfg(test)]
    pub fn with_filled(mut self, filled: Vec<Filled>) -> Self {
        self.filled = filled;
        self
    }

    /// The place the loader fills with other than a symbol's address that holds `addr`.
    pub fn filled_at(&self, addr: u64) -> Option<&Filled> {
        filled::at(&self.filled, addr)
    }

    /// The same mapping with function ranges (in address order), for tests.
    #[cfg(test)]
    pub const fn with_functions(mut self, functions: &'a [Range<u64>]) -> Self {
        self.functions = functions;
        self
    }

    /// Whether a call of `target` can never come back the way the entries of the panic machinery
    /// cannot: `target` starts a function of the unwind tables whose body has no `ret` and no
    /// jump out of itself, calls or traps somewhere, and ends in a call, a jump or a trap.
    pub fn never_returns(&self, target: u64) -> bool {
        if let Some(&known) = self.no_return.borrow().get(&target) {
            return known;
        }
        let first = self.functions.partition_point(|function| function.start < target);
        let answer =
            self.functions.get(first).is_some_and(|function| function.start == target && !self.has_exit(function));
        self.no_return.borrow_mut().insert(target, answer);
        answer
    }

    /// Whether the code of `function` holds a `ret`, a jump through a register or memory, or a
    /// jump out of its range, or runs off its end into what follows; `true` also when the body
    /// cannot be read whole. A body that only loops, with no call and no trap, counts as having
    /// an exit: it is an ordinary function to execute, not a way into a panic.
    fn has_exit(&self, function: &Range<u64>) -> bool {
        let size = function.end.saturating_sub(function.start);
        if size == 0 || size > MAX_NO_RETURN_BODY {
            return true;
        }
        let body = self.region(function.start).filter(|region| region.exec).and_then(|region| {
            let at = usize::try_from(function.start - region.start).ok()?;
            region.file_bytes().get(at..at.checked_add(usize::try_from(size).ok()?)?)
        });
        let Some(body) = body else { return true };
        let mut decoder = Decoder::with_ip(64, body, function.start, DecoderOptions::NONE);
        let mut ins = Instruction::default();
        let (mut diverges, mut last) = (false, FlowControl::Next);
        while decoder.can_decode() {
            decoder.decode_out(&mut ins);
            let flow = ins.flow_control();
            let leaves = match flow {
                FlowControl::Return | FlowControl::IndirectBranch => true,
                FlowControl::UnconditionalBranch | FlowControl::ConditionalBranch => {
                    !function.contains(&ins.near_branch_target())
                }
                _ => ins.is_invalid(),
            };
            if leaves {
                return true;
            }
            diverges |= calls_or_traps(flow);
            // Padding after the last instruction is not where the function ends.
            if ins.mnemonic() != Mnemonic::Nop {
                last = flow;
            }
        }
        // After the last instruction comes other code, so only a call that does not return, a
        // jump back or a trap may stand there.
        let ends = calls_or_traps(last) || last == FlowControl::UnconditionalBranch;
        !(diverges && ends)
    }

    /// The first address of `len` bytes at `addr` that lies in an executable segment.
    pub fn code_within(&self, addr: u64, len: usize) -> Option<u64> {
        let last = addr.checked_add(u64::try_from(len.checked_sub(1)?).ok()?)?;
        self.regions
            .iter()
            .find(|region| region.exec && region.start <= last && region.end() > addr)
            .map(|region| region.start.max(addr))
    }

    /// The first import slot (8 bytes) that `len` bytes at `addr` overlap.
    pub fn import_slot_within(&self, addr: u64, len: usize) -> Option<u64> {
        let last = addr.checked_add(u64::try_from(len.checked_sub(1)?).ok()?)?;
        // The first slot whose 8 bytes end at or after `addr`, if it starts by `last`.
        let first = self.slots.partition_point(|&slot| slot.saturating_add(7) < addr);
        self.slots.get(first).copied().filter(|&slot| slot <= last)
    }

    pub fn region(&self, addr: u64) -> Option<&Region<'a>> {
        let index = self.regions.partition_point(|region| region.start <= addr).checked_sub(1)?;
        self.regions.get(index).filter(|region| region.contains(addr))
    }

    /// Whether `addr` holds code the interpreter can fetch: a byte an executable segment stores
    /// in the file. The zero-filled rest of such a segment (its memory size past the file bytes)
    /// is none, as [`Self::code`] reads only the file bytes: a jump there is a jump outside the
    /// executable segments.
    pub fn is_code(&self, addr: u64) -> bool {
        self.region(addr).is_some_and(|region| region.exec && addr - region.start < region.stored as u64)
    }

    /// Up to 15 code bytes at `addr`, when an executable segment stores it in the file.
    pub fn code(&self, addr: u64) -> Option<&[u8]> {
        let region = self.region(addr).filter(|region| region.exec)?;
        let rest = region.file_bytes().get(usize::try_from(addr - region.start).ok()?..)?;
        (!rest.is_empty()).then(|| &rest[..rest.len().min(15)])
    }

    /// The `(slot, name)` of the import a synthetic address stands for.
    pub fn import_at(&self, addr: u64) -> Option<(u64, &str)> {
        let delta = addr.checked_sub(IMPORT_BASE)?;
        if delta % 16 != 0 {
            return None;
        }
        let (slot, name) = self.imports.get(usize::try_from(delta / 16).ok()?)?;
        Some((*slot, name.as_str()))
    }

    /// The import named by the slot at `place`.
    pub fn import_slot(&self, place: u64) -> Option<&str> {
        self.imports.iter().find(|(slot, _)| *slot == place).map(|(_, name)| name.as_str())
    }
}

fn import_address(index: usize) -> u64 {
    IMPORT_BASE + 16 * u64::try_from(index).unwrap_or(0)
}

fn put(bytes: &mut [u8], at: u64, value: u64) {
    let Ok(at) = usize::try_from(at) else { return };
    if let Some(slot) = at.checked_add(8).and_then(|end| bytes.get_mut(at..end)) {
        slot.copy_from_slice(&value.to_le_bytes());
    }
}
