/*
 * XRef — bounded offline CFI stack unwinding
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */
use super::types::Sample;
use super::types::remove_slide;
use crate::image::Image;
use gimli::{
    BaseAddresses, CfaRule, CieOrFde, EhFrame, EndianSlice, FrameDescriptionEntry, LittleEndian, Register,
    RegisterRule, UnwindContext, UnwindSection,
};
use object::{Object, ObjectSection};

const MAX_FRAMES: usize = 512;
/// The most return addresses whose unwind rules are kept: a large binary has far more than the
/// first 4096, and each one missing costs a lookup per frame of every sample through it.
const MAX_CACHED_RULES: usize = 1 << 18;
/// DWARF numbers of the x86-64 System V callee-saved registers: `rbx`, `rbp`, `r12`..`r15`.
const CALLEE_SAVED: [usize; 6] = [3, 6, 12, 13, 14, 15];
const PERF_TO_DWARF: [(usize, usize); 17] = [
    (0, 0),
    (1, 3),
    (2, 2),
    (3, 1),
    (4, 4),
    (5, 5),
    (6, 6),
    (7, 7),
    (8, 16),
    (16, 8),
    (17, 9),
    (18, 10),
    (19, 11),
    (20, 12),
    (21, 13),
    (22, 14),
    (23, 15),
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnwindResult {
    /// Runtime IPs, leaf first; the last frame may be outside the target image.
    pub frames: Vec<u64>,
    pub stop_reason: &'static str,
}

pub struct Unwinder<'a> {
    image: &'a Image,
    frame: EhFrame<EndianSlice<'a, LittleEndian>>,
    bases: BaseAddresses,
    slide: i64,
    /// The FDEs of `.eh_frame`, sorted by their first address: parsed once and found by binary
    /// search, where gimli's `fde_for_address` walks and parses the whole section per address.
    fdes: Vec<FrameDescriptionEntry<EndianSlice<'a, LittleEndian>>>,
    rules: std::sync::RwLock<std::collections::HashMap<u64, Result<std::sync::Arc<CachedRules>, &'static str>>>,
}

struct CachedRules {
    cfa_register: usize,
    cfa_offset: i64,
    return_register: usize,
    return_rule: RegisterRule<usize>,
    registers: Vec<RegisterRule<usize>>,
}

impl<'a> Unwinder<'a> {
    pub fn new(image: &'a Image, slide: i64) -> Result<Self, String> {
        let file = crate::image_format::parse(&image.data).map_err(|error| error.to_string())?;
        let section = file.section_by_name(".eh_frame").ok_or("missing .eh_frame")?;
        let bytes = section.data().map_err(|error| error.to_string())?;
        let mut bases = BaseAddresses::default().set_eh_frame(section.address());
        if let Some(header) = file.section_by_name(".eh_frame_hdr") {
            bases = bases.set_eh_frame_hdr(header.address());
        }
        if let Some(text) = file.section_by_name(".text") {
            bases = bases.set_text(text.address());
        }
        if let Some(got) = file.section_by_name(".got") {
            bases = bases.set_got(got.address());
        }
        let frame = EhFrame::new(bytes, LittleEndian);
        let fdes = fde_index(&frame, &bases);
        Ok(Self { image, frame, bases, slide, fdes, rules: std::sync::RwLock::new(std::collections::HashMap::new()) })
    }

    fn rules(&self, static_ip: u64) -> Result<std::sync::Arc<CachedRules>, &'static str> {
        if let Some(cached) = self.rules.read().map_err(|_| "cfi_cache_poisoned")?.get(&static_ip) {
            return cached.clone();
        }
        let parsed = (|| {
            let fde = fde_at(&self.fdes, static_ip).ok_or("missing_fde")?;
            let mut context = UnwindContext::new();
            let row = fde
                .unwind_info_for_address(&self.frame, &self.bases, &mut context, static_ip)
                .map_err(|_| "invalid_cfi")?;
            let CfaRule::RegisterAndOffset { register, offset } = row.cfa() else {
                return Err("unsupported_cfa_expression");
            };
            let return_register = fde.cie().return_address_register();
            Ok(std::sync::Arc::new(CachedRules {
                cfa_register: usize::from(register.0),
                cfa_offset: *offset,
                return_register: usize::from(return_register.0),
                return_rule: row.register(return_register),
                registers: (0..16).map(|index| row.register(Register(index))).collect(),
            }))
        })();
        let mut cache = self.rules.write().map_err(|_| "cfi_cache_poisoned")?;
        if cache.len() < MAX_CACHED_RULES {
            cache.insert(static_ip, parsed.clone());
        }
        parsed
    }

    #[cfg(test)]
    pub fn unwind(&self, sample: &Sample, requested_frames: usize) -> UnwindResult {
        unwind_with(sample, requested_frames, |_, _| Some(self))
    }
}

/// Every FDE of `frame` that parses, sorted by its first address. An entry that does not parse is
/// left out, so only the addresses it covers stop with `missing_fde`.
fn fde_index<'a>(
    frame: &EhFrame<EndianSlice<'a, LittleEndian>>,
    bases: &BaseAddresses,
) -> Vec<FrameDescriptionEntry<EndianSlice<'a, LittleEndian>>> {
    let mut fdes = Vec::new();
    let mut entries = frame.entries(bases);
    while let Ok(Some(entry)) = entries.next() {
        if let CieOrFde::Fde(partial) = entry
            && let Ok(fde) = partial.parse(EhFrame::cie_from_offset)
            && fde.len() > 0
        {
            fdes.push(fde);
        }
    }
    fdes.sort_by_key(FrameDescriptionEntry::initial_address);
    fdes
}

/// The FDE of `fdes` (sorted by [`fde_index`]) covering `address`. FDEs do not overlap in a linked
/// binary; the few before the binary search's answer are tried too, so a nested one cannot hide
/// the one around it.
fn fde_at<'f, 'a>(
    fdes: &'f [FrameDescriptionEntry<EndianSlice<'a, LittleEndian>>],
    address: u64,
) -> Option<&'f FrameDescriptionEntry<EndianSlice<'a, LittleEndian>>> {
    let after = fdes.partition_point(|fde| fde.initial_address() <= address);
    fdes[..after].iter().rev().take(4).find(|fde| fde.contains(address))
}

pub fn unwind_with<'a, 'image: 'a>(
    sample: &Sample,
    requested_frames: usize,
    resolve: impl FnMut(u64, bool) -> Option<&'a Unwinder<'image>>,
) -> UnwindResult {
    unwind_from(sample, sample.ip, requested_frames, resolve)
}

/// The user IP saved with a sample (`PERF_REG_X86_IP`): for a sample taken in the kernel, where
/// the thread entered it; the user stack unwinds from there.
pub fn user_ip(sample: &Sample) -> Option<u64> {
    const PERF_REG_X86_IP: u32 = 8;
    if sample.registers_mask & (1_u64 << PERF_REG_X86_IP) == 0 {
        return None;
    }
    let index = (sample.registers_mask & ((1_u64 << PERF_REG_X86_IP) - 1)).count_ones() as usize;
    sample.registers.get(index).copied().filter(|ip| *ip != 0)
}

/// Unwinds the user stack of `sample` from `start` (the sampled IP, or [`user_ip`]).
pub fn unwind_from<'a, 'image: 'a>(
    sample: &Sample,
    start: u64,
    requested_frames: usize,
    mut resolve: impl FnMut(u64, bool) -> Option<&'a Unwinder<'image>>,
) -> UnwindResult {
    let mut frames = vec![start];
    let Some(mut registers) = perf_registers(sample, start) else {
        return UnwindResult { frames, stop_reason: "registers_unavailable" };
    };
    let Some(stack_base) = registers[7] else {
        return UnwindResult { frames, stop_reason: "stack_pointer_unavailable" };
    };
    let limit = requested_frames.clamp(1, MAX_FRAMES);
    while frames.len() < limit {
        let ip = *frames.last().unwrap_or(&0);
        let Some(unwinder) = resolve(ip, frames.len() != 1) else {
            return UnwindResult { frames, stop_reason: "unverified_or_unmapped_module" };
        };
        let lookup = if frames.len() == 1 { Some(ip) } else { ip.checked_sub(1) };
        let Some(static_ip) = lookup.and_then(|value| remove_slide(value, unwinder.slide)) else {
            return UnwindResult { frames, stop_reason: "address_overflow" };
        };
        if unwinder.image.function_at(static_ip).is_none() {
            return UnwindResult { frames, stop_reason: "outside_mapped_function" };
        }
        let rules = match unwinder.rules(static_ip) {
            Ok(rules) => rules,
            Err(stop_reason) => return UnwindResult { frames, stop_reason },
        };
        let Some(cfa) = registers
            .get(rules.cfa_register)
            .copied()
            .flatten()
            .and_then(|base| base.checked_add_signed(rules.cfa_offset))
        else {
            return UnwindResult { frames, stop_reason: "cfa_register_unavailable" };
        };
        if registers[7].is_none_or(|rsp| cfa <= rsp) {
            return UnwindResult { frames, stop_reason: "non_increasing_stack" };
        }
        let Some(return_ip) =
            recover(&rules.return_rule, rules.return_register, cfa, &registers, stack_base, &sample.user_stack)
        else {
            return UnwindResult { frames, stop_reason: "return_address_unavailable" };
        };
        if return_ip == 0 {
            return UnwindResult { frames, stop_reason: "end_of_stack" };
        }
        let mut previous = [None; 17];
        for (index, value) in previous.iter_mut().enumerate().take(16) {
            *value = match &rules.registers[index] {
                // A callee-saved register with no rule keeps its value in the caller (SysV ABI);
                // a frame whose CFA is rbp- or rbx-based then still unwinds after a leaf.
                RegisterRule::Undefined if CALLEE_SAVED.contains(&index) => registers[index],
                rule => recover(rule, index, cfa, &registers, stack_base, &sample.user_stack),
            };
        }
        previous[7] = Some(cfa);
        previous[16] = Some(return_ip);
        registers = previous;
        frames.push(return_ip);
    }
    UnwindResult { frames, stop_reason: "frame_limit" }
}

fn perf_registers(sample: &Sample, ip: u64) -> Option<[Option<u64>; 17]> {
    if sample.registers.len() != sample.registers_mask.count_ones() as usize {
        return None;
    }
    let mut out = [None; 17];
    let mut values = sample.registers.iter();
    for bit in 0..64 {
        if sample.registers_mask & (1_u64 << bit) == 0 {
            continue;
        }
        let value = *values.next()?;
        if let Some((_, dwarf)) = PERF_TO_DWARF.iter().find(|(perf, _)| *perf == bit) {
            out[*dwarf] = Some(value);
        }
    }
    out[16] = Some(ip);
    Some(out)
}

fn recover<T: gimli::ReaderOffset>(
    rule: &RegisterRule<T>,
    target: usize,
    cfa: u64,
    registers: &[Option<u64>; 17],
    base: u64,
    stack: &[u8],
) -> Option<u64> {
    match rule {
        RegisterRule::SameValue => registers.get(target).copied().flatten(),
        RegisterRule::Register(register) => registers.get(usize::from(register.0)).copied().flatten(),
        RegisterRule::ValOffset(offset) => cfa.checked_add_signed(*offset),
        RegisterRule::Constant(value) => Some(*value),
        RegisterRule::Offset(offset) => {
            let address = cfa.checked_add_signed(*offset)?;
            let start = usize::try_from(address.checked_sub(base)?).ok()?;
            let end = start.checked_add(8)?;
            Some(u64::from_le_bytes(stack.get(start..end)?.try_into().ok()?))
        }
        _ => None,
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::{fde_at, fde_index};
    use gimli::{BaseAddresses, CieOrFde, EhFrame, FrameDescriptionEntry, LittleEndian, UnwindSection};
    use object::{Object, ObjectSection};

    #[test]
    fn the_sorted_fde_index_finds_what_the_linear_walk_finds() -> Result<(), Box<dyn std::error::Error>> {
        // The test binary itself: thousands of FDEs from Rust code and the C runtime.
        let bytes = std::fs::read(std::env::current_exe()?)?;
        let file = object::File::parse(bytes.as_slice())?;
        let section = file.section_by_name(".eh_frame").ok_or("no .eh_frame")?;
        let frame = EhFrame::new(section.data()?, LittleEndian);
        let bases = BaseAddresses::default().set_eh_frame(section.address());
        let fdes = fde_index(&frame, &bases);
        assert!(fdes.len() > 1_000, "{} FDEs", fdes.len());
        // The FDEs in file order, as gimli's walk meets them: the first that covers an address wins.
        let mut in_order = Vec::new();
        let mut entries = frame.entries(&bases);
        while let Some(entry) = entries.next()? {
            if let CieOrFde::Fde(partial) = entry {
                in_order.push(partial.parse(EhFrame::cie_from_offset)?);
            }
        }
        let found = |address: u64| fde_at(&fdes, address).map(FrameDescriptionEntry::initial_address);
        let first = |address: u64| {
            in_order.iter().find(|fde| fde.contains(address)).map(FrameDescriptionEntry::initial_address)
        };
        let step = (fdes.len() / 400).max(1);
        for fde in fdes.iter().step_by(step) {
            let (start, end) = (fde.initial_address(), fde.initial_address() + fde.len());
            for address in [start, start + fde.len() / 2, end - 1, end, start.wrapping_sub(1)] {
                assert_eq!(found(address), first(address), "{address:#x}");
            }
        }
        // And gimli's own walk itself, slow on a binary this size, on a few addresses.
        for fde in fdes.iter().step_by(fdes.len() / 4) {
            let address = fde.initial_address() + fde.len() / 2;
            let walked = frame.fde_for_address(&bases, address, EhFrame::cie_from_offset)?;
            assert_eq!(found(address), Some(walked.initial_address()), "{address:#x}");
        }
        Ok(())
    }
}
