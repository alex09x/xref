/*
 * XRef — Per-case memory of the `run` interpreter
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! The memory one case sees: the shared image mapping under copy-on-write pages, a private
//! stack, and the pages `--mem` bytes were written to. Reads outside them stop the case; writes
//! outside the stack are recorded for the report. An access whose bytes run past the end of the
//! address space stops at its first address; an empty access touches nothing.

use std::collections::{HashMap, HashSet};

use super::mapping::Mapping;
use super::stop::{Fault, Reason};

pub const PAGE: u64 = 0x1000;
/// The private stack occupies `[STACK_TOP - STACK_SIZE, STACK_TOP)`.
pub const STACK_TOP: u64 = 0x7ff0_0000_0000;
pub const STACK_SIZE: u64 = 0x80_0000;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Backing {
    Stack,
    User,
    Image { writable: bool, exec: bool },
}

pub struct Memory<'m, 'a> {
    map: &'m Mapping<'a>,
    pages: HashMap<u64, Box<[u8]>>,
    user: HashSet<u64>,
    /// `(first, last)` addresses of every reported write, both inclusive.
    writes: Vec<(u64, u64)>,
    /// The bytes of places the loader fills that this case stored: only those can be read.
    given: HashSet<u64>,
}

const fn page_of(addr: u64) -> u64 {
    addr & !(PAGE - 1)
}

pub const fn in_stack(addr: u64) -> bool {
    addr < STACK_TOP && addr >= STACK_TOP - STACK_SIZE
}

/// The last address of `len` bytes at `addr` (`None` for an empty span), or a fault at `addr` when
/// the span runs past the end of the address space.
pub fn span(addr: u64, len: usize, reason: Reason) -> Result<Option<u64>, Fault> {
    let Some(extra) = len.checked_sub(1) else { return Ok(None) };
    u64::try_from(extra).ok().and_then(|extra| addr.checked_add(extra)).map(Some).ok_or_else(|| Fault::at(reason, addr))
}

/// The address `offset` bytes after `addr`, inside a span [`span`] accepted.
fn offset_addr(addr: u64, offset: usize) -> u64 {
    addr.wrapping_add(u64::try_from(offset).unwrap_or(0))
}

fn unsupported_at(at: u64, detail: String) -> Fault {
    Fault { detail: Some(detail), ..Fault::at(Reason::UnsupportedInstruction, at) }
}

impl<'m, 'a> Memory<'m, 'a> {
    pub fn new(map: &'m Mapping<'a>) -> Self {
        Self { map, pages: HashMap::new(), user: HashSet::new(), writes: Vec::new(), given: HashSet::new() }
    }

    /// The image comes before `--mem` pages, so a page shared with a segment keeps its protection.
    fn backing(&self, addr: u64) -> Option<Backing> {
        if in_stack(addr) {
            return Some(Backing::Stack);
        }
        if let Some(region) = self.map.region(addr) {
            return Some(Backing::Image { writable: region.writable, exec: region.exec });
        }
        self.user.contains(&page_of(addr)).then_some(Backing::User)
    }

    fn image_byte(&self, addr: u64) -> u8 {
        self.map
            .region(addr)
            .and_then(|region| region.bytes.get(usize::try_from(addr - region.start).ok()?).copied())
            .unwrap_or(0)
    }

    fn byte(&self, addr: u64) -> Result<u8, Fault> {
        let backing = self.backing(addr).ok_or_else(|| Fault::at(Reason::UnmappedRead, addr))?;
        if backing != Backing::Stack
            && let Some(place) = self.map.filled_at(addr)
            && !self.given.contains(&addr)
        {
            return Err(unsupported_at(addr, place.read_detail()));
        }
        if let Some(page) = self.pages.get(&page_of(addr)) {
            return Ok(page[usize::try_from(addr - page_of(addr)).unwrap_or(0)]);
        }
        Ok(if matches!(backing, Backing::Image { .. }) { self.image_byte(addr) } else { 0 })
    }

    /// The page holding `addr`, copied from the image the first time it is written. A stack page
    /// starts zeroed even where a segment of the image lies under the stack.
    fn page_mut(&mut self, addr: u64) -> &mut [u8] {
        let base = page_of(addr);
        if !self.pages.contains_key(&base) {
            let image = |offset| if in_stack(base) { 0 } else { self.image_byte(base + offset) };
            let page: Box<[u8]> = (0..PAGE).map(image).collect();
            self.pages.insert(base, page);
        }
        self.pages.entry(base).or_default()
    }

    /// Store `len` bytes, byte `i` being `byte(i)`, in a span [`span`] accepted.
    fn store(&mut self, addr: u64, len: usize, byte: impl Fn(usize) -> u8) {
        for offset in 0..len {
            let at = offset_addr(addr, offset);
            let index = usize::try_from(at - page_of(at)).unwrap_or(0);
            self.page_mut(at)[index] = byte(offset);
            if !in_stack(at) && self.map.filled_at(at).is_some() {
                self.given.insert(at);
            }
        }
    }

    pub fn read_bytes(&self, addr: u64, len: usize) -> Result<Vec<u8>, Fault> {
        span(addr, len, Reason::UnmappedRead)?;
        (0..len).map(|offset| self.byte(offset_addr(addr, offset))).collect()
    }

    /// A little-endian value of `bits` (8, 16, 32 or 64) at `addr`.
    pub fn read(&self, addr: u64, bits: u32) -> Result<u64, Fault> {
        let len = usize::try_from(bits / 8).unwrap_or(0).min(8);
        span(addr, len, Reason::UnmappedRead)?;
        let mut value = 0u64;
        for offset in 0..len {
            value |= u64::from(self.byte(offset_addr(addr, offset))?) << (8 * offset);
        }
        Ok(value)
    }

    pub fn read_u128(&self, addr: u64) -> Result<u128, Fault> {
        span(addr, 16, Reason::UnmappedRead)?;
        let mut bytes = [0u8; 16];
        for (offset, slot) in bytes.iter_mut().enumerate() {
            *slot = self.byte(offset_addr(addr, offset))?;
        }
        Ok(u128::from_le_bytes(bytes))
    }

    /// Check that `len` bytes at `addr` accept a write; the runs outside the stack are returned.
    /// Writable code and GOT slots are outside what the interpreter models, so writing them is a
    /// stop; code that is not writable is read-only memory like any other.
    fn check_write(&self, addr: u64, len: usize) -> Result<Vec<(u64, u64)>, Fault> {
        span(addr, len, Reason::UnmappedWrite)?;
        let mut runs: Vec<(u64, u64)> = Vec::new();
        let mut image = false;
        for offset in 0..len {
            let at = offset_addr(addr, offset);
            match self.backing(at) {
                None => return Err(Fault::at(Reason::UnmappedWrite, at)),
                Some(Backing::Image { writable: false, .. }) => return Err(Fault::at(Reason::WriteToReadonly, at)),
                Some(Backing::Image { exec: true, .. }) => {
                    return Err(unsupported_at(at, format!("write to an executable segment at {at:#x}")));
                }
                Some(Backing::Stack) => continue,
                Some(Backing::Image { .. }) => image = true,
                Some(Backing::User) => {}
            }
            match runs.last_mut() {
                Some(run) if run.1.checked_add(1) == Some(at) => run.1 = at,
                _ => runs.push((at, at)),
            }
        }
        if image && let Some(slot) = self.map.import_slot_within(addr, len) {
            return Err(unsupported_at(slot, format!("write to the GOT slot at {slot:#x}")));
        }
        Ok(runs)
    }

    /// Whether `len` bytes at `addr` accept a write, without writing them.
    pub fn check_writable(&self, addr: u64, len: usize) -> Result<(), Fault> {
        self.check_write(addr, len).map(drop)
    }

    /// Write `bytes` at `addr`: the stack, `--mem` pages and writable data segments accept it.
    pub fn write_bytes(&mut self, addr: u64, bytes: &[u8]) -> Result<(), Fault> {
        let runs = self.check_write(addr, bytes.len())?;
        self.store(addr, bytes.len(), |offset| bytes[offset]);
        self.writes.extend(runs);
        Ok(())
    }

    /// Write `len` copies of `byte` at `addr`, checked like [`Self::write_bytes`].
    pub fn fill(&mut self, addr: u64, len: usize, byte: u8) -> Result<(), Fault> {
        let runs = self.check_write(addr, len)?;
        self.store(addr, len, |_| byte);
        self.writes.extend(runs);
        Ok(())
    }

    pub fn write(&mut self, addr: u64, bits: u32, value: u64) -> Result<(), Fault> {
        let len = usize::try_from(bits / 8).unwrap_or(0);
        self.write_bytes(addr, &value.to_le_bytes()[..len.min(8)])
    }

    /// Set up `--mem` bytes before the run: unmapped pages become mapped, image bytes are
    /// overwritten in this case's copy, and nothing is recorded as a write of the function. A span
    /// past the end of the address space is rejected when the case is parsed and ignored here.
    pub fn poke(&mut self, addr: u64, bytes: &[u8]) {
        if span(addr, bytes.len(), Reason::UnmappedWrite).is_err() {
            return;
        }
        for offset in 0..bytes.len() {
            let at = offset_addr(addr, offset);
            if self.backing(at).is_none() {
                self.user.insert(page_of(at));
            }
        }
        self.store(addr, bytes.len(), |offset| bytes[offset]);
    }

    /// The bytes written outside the stack, as merged ranges in address order.
    pub fn writes(&self) -> Vec<(u64, Vec<u8>)> {
        let mut ranges = self.writes.clone();
        ranges.sort_unstable();
        let mut merged: Vec<(u64, u64)> = Vec::new();
        for (first, last) in ranges {
            match merged.last_mut() {
                Some(previous) if first <= previous.1.saturating_add(1) => previous.1 = previous.1.max(last),
                _ => merged.push((first, last)),
            }
        }
        merged
            .into_iter()
            .map(|(first, last)| {
                let len = usize::try_from(last - first).map_or(0, |extra| extra.saturating_add(1));
                let bytes = (0..len).map(|offset| self.byte(offset_addr(first, offset)).unwrap_or(0)).collect();
                (first, bytes)
            })
            .collect()
    }
}
