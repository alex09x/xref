/*
 * xref — Ultra blazing fast cross-references of an x86-64 ELF binary
 * Copyright (c) 2026 Alexander Panasenko
 *
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! `path --via-vtables`: candidate edges through `dyn Trait` calls. A Rust vtable is
//! `[drop_in_place, size, align, method...]` in relocated data; a call through it is
//! `call qword ptr [rax+OFF]` with the vtable in `rax`, or on arm64 `ldr xN, [xM, #OFF]` and then
//! `blr xN`. Without knowing the concrete type, every method stored at `OFF` of some vtable is a
//! candidate callee of that call. The edges are a guess (any implementor), so `path` marks them and
//! uses them only when asked.

use std::collections::HashMap;

use iced_x86::{OpKind, Register};

use super::CallGraph;
use crate::image::Image;

/// Methods a vtable may hold; longer runs of function pointers are tables of another kind.
const MAX_METHODS: u64 = 256;

/// Largest alignment a type can have.
const MAX_ALIGN: u64 = 1 << 29;

/// Candidate callers of vtable methods.
pub struct Candidates {
    /// Indirect call sites `call [reg+off]` by `off`: `(calling function, call address)`.
    sites: HashMap<u64, Vec<(u64, u64)>>,
    /// The vtable offsets each method is stored at.
    methods: HashMap<u64, Vec<u64>>,
    /// The image holds arm64 code: the summary names its form of the call.
    arm64: bool,
}

fn word(image: &Image, at: u64) -> Option<u64> {
    image.read(at, 8).and_then(|bytes| bytes.try_into().ok()).map(u64::from_le_bytes)
}

/// The method slots of a vtable starting at `start`: a pointer to a function (`drop_in_place`)
/// or a zero word without a relocation, a plain size, a power-of-two alignment, then pointers to
/// function starts.
pub fn vtable_methods(image: &Image, start: u64) -> Vec<(u64, u64)> {
    let pointer =
        |at: u64| image.pointers.binary_search_by_key(&at, |(place, _)| *place).ok().map(|i| image.pointers[i].1);
    let function = |at: u64| pointer(at).filter(|&target| image.function_at(target).is_some_and(|f| f.start == target));
    // A relocated slot (RELA) holds zero in the file too, so zero counts only without a relocation;
    // a pointer to data at +0 is a record, not a vtable.
    let drop_ok = function(start).is_some() || (pointer(start).is_none() && word(image, start) == Some(0));
    let size_ok = pointer(start + 8).is_none() && word(image, start + 8).is_some_and(|size| size < 1 << 32);
    let align_ok = pointer(start + 16).is_none()
        && word(image, start + 16).is_some_and(|align| align.is_power_of_two() && align <= MAX_ALIGN);
    if !(drop_ok && size_ok && align_ok) {
        return Vec::new();
    }
    (0..MAX_METHODS)
        .map(|k| start + 24 + k * 8)
        .map_while(|at| function(at).map(|target| (at - start, target)))
        .collect()
}

/// `call qword ptr [reg+off]` (no index, not RIP-relative, not a stack slot): the offset. A call
/// through `[rsp+off]` invokes a closure or function pointer spilled to the stack.
fn slot_offset(image: &Image, ip: u64) -> Option<u64> {
    let bytes = image.read(ip, 15).or_else(|| image.read(ip, 7))?;
    let instruction = crate::scan::decoder(bytes, ip).decode();
    (instruction.op0_kind() == OpKind::Memory
        && !instruction.is_ip_rel_memory_operand()
        && !matches!(instruction.memory_base().full_register(), Register::None | Register::RSP)
        && instruction.memory_index() == Register::None)
        .then(|| instruction.memory_displacement64())
        .filter(|&off| method_offset(off))
}

/// An offset a vtable method may be stored at: past drop, size and align, one word apart.
fn method_offset(off: u64) -> bool {
    (24..24 + MAX_METHODS * 8).contains(&off) && off.is_multiple_of(8)
}

/// Instructions looked back from a `blr` for the load of its register.
const LOOKBACK: u64 = 8;

/// `blr xN` at `ip`, with `xN` loaded by `ldr xN, [xM, #off]` (`xM` not `sp`) earlier in the
/// same straight run of `function`: the offset. Anything else that writes `xN` in between, or a
/// branch, leaves the call unexplained, as does a function pointer passed in a register.
fn arm64_slot_offset(image: &Image, function: u64, ip: u64) -> Option<u64> {
    use crate::arm64::decode::{Kind, decode};
    let at = |pc: u64| {
        let word: [u8; 4] = image.read(pc, 4)?.try_into().ok()?;
        Some(decode(u32::from_le_bytes(word), pc))
    };
    let Kind::IndirectCall(register) = at(ip)? else { return None };
    let mut pc = ip;
    for _ in 0..LOOKBACK {
        pc = pc.checked_sub(4).filter(|&pc| pc >= function)?;
        match at(pc)? {
            Kind::Memory { load: true, rt, rn, offset, wide: true, vector: false } if rt == register => {
                return (rn != 31).then_some(offset).filter(|&off| method_offset(off));
            }
            Kind::Memory { load: true, rt, vector: false, .. } | Kind::Literal { load: true, rt, .. }
                if rt == register =>
            {
                return None;
            }
            Kind::Adr { rd, .. } | Kind::Adrp { rd, .. } | Kind::AddImm { rd, .. } if rd == register => return None,
            Kind::Other { rd, rd2, writeback }
                if rd == register || rd2 == Some(register) || writeback == Some(register) =>
            {
                return None;
            }
            Kind::Call(_) | Kind::Jump(_) | Kind::IndirectCall(_) | Kind::IndirectJump(_) | Kind::Return => {
                return None;
            }
            _ => {}
        }
    }
    None
}

impl Candidates {
    pub fn build(image: &Image, graph: &CallGraph) -> Self {
        let arm64 = image.metadata.arm64;
        let mut sites: HashMap<u64, Vec<(u64, u64)>> = HashMap::new();
        for (&function, ips) in &graph.unresolved {
            for &ip in ips {
                let off = if arm64 { arm64_slot_offset(image, function, ip) } else { slot_offset(image, ip) };
                if let Some(off) = off {
                    sites.entry(off).or_default().push((function, ip));
                }
            }
        }
        // A vtable starts at a drop pointer, or at a zero word followed by size and align.
        let mut starts: Vec<u64> = image.pointers.iter().map(|(place, _)| *place).collect();
        starts.extend(image.pointers.iter().filter_map(|(place, _)| place.checked_sub(24)));
        starts.sort_unstable();
        starts.dedup();
        let mut methods: HashMap<u64, Vec<u64>> = HashMap::new();
        for start in starts {
            for (off, function) in vtable_methods(image, start) {
                let offsets = methods.entry(function).or_default();
                if sites.contains_key(&off) && !offsets.contains(&off) {
                    offsets.push(off);
                }
            }
        }
        Self { sites, methods, arm64 }
    }

    /// `methods M at N offsets, K dyn call sites` for the output.
    pub fn summary(&self) -> String {
        let offsets: std::collections::HashSet<u64> = self.methods.values().flatten().copied().collect();
        let methods = self.methods.values().filter(|offsets| !offsets.is_empty()).count();
        let sites: usize = self.sites.values().map(Vec::len).sum();
        format!(
            "via vtables: {methods} vtable methods at {} slot offsets, {sites} dyn call sites {} as candidate edges",
            offsets.len(),
            self.form()
        )
    }

    /// The instructions of a dyn call on this image's architecture.
    pub const fn form(&self) -> &'static str {
        if self.arm64 { "`ldr xN, [xM, #off]; blr xN`" } else { "`call [reg+off]`" }
    }

    /// The calls that may reach `function` through a vtable: `(call address, calling function)`.
    pub fn callers(&self, function: u64) -> Vec<(u64, u64)> {
        self.methods
            .get(&function)
            .into_iter()
            .flatten()
            .flat_map(|off| self.sites.get(off).into_iter().flatten())
            .map(|&(caller, ip)| (ip, caller))
            .collect()
    }
}

#[cfg(test)]
#[path = "vtable_paths_tests.rs"]
mod tests;
