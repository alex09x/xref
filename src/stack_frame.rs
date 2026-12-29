/*
 * xref — Ultra blazing fast cross-references of an x86-64 ELF binary
 * Copyright (c) 2026 Alexander Panasenko
 *
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Stack-frame layout & alias safety: tracks `rsp` deltas across the CFG, normalizes local stack
//! displacements (`slot_<hex>`), detects `mov reg, rsp` / `lea reg, [rsp+off]` address-taking and
//! byte-interval overlaps, and proves immutable 8-byte ABI parameter spills.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::ops::Range;

use iced_x86::{FlowControl, Instruction, InstructionInfoFactory, Mnemonic, OpAccess, OpKind, Register};

use crate::expr::ABI_ARGS;
use crate::image::Image;
use crate::prologue::Prologue;
use crate::scan::decode;
use crate::sig::FnSig;
use crate::stack_args::Place;
use crate::stack_pointer::{Code, Track};
use crate::tables::{Table, arms_within};

#[derive(Clone, Debug, Default)]
pub struct StackSlot {
    pub offset: i64,
    pub max_width: u8,
    pub widths_mask: u8,
    pub reads: usize,
    pub writes: usize,
    pub addr_taken: bool,
    pub overlapping: bool,
    pub entry_arg_write: Option<(usize, usize)>,
    first_read_ord: Option<usize>,
}

impl StackSlot {
    pub fn at(offset: i64) -> Self {
        Self { offset, ..Self::default() }
    }

    /// A number that the code puts aside with all 16 bytes of its register has no more than 8.
    const fn holds_number(&mut self) {
        self.widths_mask = self.widths_mask & !width_bit(16) | width_bit(8);
        self.max_width = 8;
    }
}

#[derive(Default)]
pub struct StackFrame {
    pub slots: BTreeMap<i64, StackSlot>,
    pub norm_by_ip: HashMap<u64, i64>,
    /// The accesses to the arguments that the caller left on the stack.
    pub arg_by_ip: HashMap<u64, Place>,
    /// The lowest place of the accesses with an index register.
    pub indexed_by_ip: HashMap<u64, i64>,
    /// `rsp` at the instructions that use it as a value.
    pub rsp_by_ip: HashMap<u64, i64>,
    /// `rsp` at each call, and at each jump that ends the function, from its value at the entry.
    pub sp_at_call: HashMap<u64, i64>,
    /// The places of numbers that are put aside with all of their registers, with the types ([`crate::wide_slots`]).
    pub aside: BTreeMap<i64, Option<&'static str>>,
    /// What the code loads from a place through its address, when it does nothing else with that.
    pub through: BTreeMap<i64, iced_x86::MemorySize>,
    /// `rsp` behind the instructions of 64-bit code that move it, from its value at the entry: at a push it is the
    /// place of the value.
    pub sp_behind: HashMap<u64, i64>,
    /// `rsp` after the prologue, from its value at the entry: where `slot_0` is.
    pub frame_sp: i64,
    pub spill_to_arg: HashMap<i64, String>,
    /// The places of 16 bytes that are two slots of 8 bytes ([`crate::wide_slots`]).
    pub split: BTreeSet<i64>,
    /// The numbers that the code also moves in parts, with their types ([`crate::stack_numbers`]).
    pub numbers: BTreeMap<i64, &'static str>,
    /// Where the number starts that an instruction reads a part of, when numbers in the places around it overlap.
    pub owners: HashMap<u64, i64>,
    pub sp_exact: bool,
    /// The instructions that save registers for the caller or restore them ([`crate::saves`]).
    pub saves: HashSet<u64>,
    /// Which pushes the calls of 32-bit code take.
    pub passed: crate::i386::passed::Passed,
}

const fn width_bit(bytes: usize) -> u8 {
    match bytes {
        1 => 1,
        2 => 2,
        4 => 4,
        8 => 8,
        16 => 16,
        _ => 32,
    }
}

struct ScanEnv<'a> {
    track: &'a Track,
    frame_sp: i64,
    rbp_sp: Option<i64>,
    any_indexed: bool,
    /// Where 16 bytes at once are read or written.
    whole: BTreeSet<i64>,
}

/// Whether `ins` uses `rsp` as a value: `mov [mem], rsp` stores the address of the lowest local (#491).
/// A comparison looks at how much stack is left.
fn uses_rsp(ins: &Instruction, rbp_sp: Option<i64>) -> bool {
    let is = |operand: u32, reg: Register| {
        ins.op_kind(operand) == OpKind::Register && ins.op_register(operand).full_register() == reg
    };
    let sets_frame = rbp_sp.is_some() && ins.mnemonic() == Mnemonic::Mov && is(0, Register::RBP);
    let checks = matches!(ins.mnemonic(), Mnemonic::Cmp | Mnemonic::Test);
    !sets_frame && !checks && (0..ins.op_count()).any(|operand| is(operand, Register::RSP))
}

impl StackFrame {
    pub fn analyze(image: &Image, function: &Range<u64>, sig: &FnSig, jt: &[Table]) -> Self {
        let Some(bytes) = image.code(function) else { return Self::default() };
        let mut leaders = arms_within(jt, function);
        leaders.insert(function.start);
        let mut insns = Vec::new();
        decode(bytes, function.start, |ins| {
            if let Some(t) = crate::scan::target_within(ins, function) {
                leaders.insert(t);
            }
            if !matches!(ins.flow_control(), FlowControl::Next | FlowControl::Call | FlowControl::IndirectCall) {
                let nx = ins.next_ip();
                if function.contains(&nx) {
                    leaders.insert(nx);
                }
            }
            insns.push(*ins);
        });
        // A frame pointer set from rsp after the allocation reads as rsp (#338).
        crate::frame_alias::canonical(&mut insns);
        crate::i386::pic::canonical(image, &mut insns, jt);
        if insns.is_empty() {
            return Self::default();
        }
        let mut prologue = Prologue::read(&insns);
        prologue.rbp_sp = prologue.rbp_sp.filter(|_| sig.uses_fp);
        let starts: Vec<u64> = leaders.into_iter().collect();
        let code = Code { insns: &insns, starts: &starts, tables: jt };
        let track = Track::new(image, code, &prologue);
        let Prologue { frame_sp, rbp_sp, saves } = prologue;
        let arg_by_ip = sig.stack.places.clone();
        let mut out = Self { sp_exact: track.exact, saves, frame_sp, arg_by_ip, ..Self::default() };
        let mut env = ScanEnv { track: &track, frame_sp, rbp_sp, any_indexed: false, whole: BTreeSet::new() };
        let (mut abi_unmodified, mut in_entry) = (0b0011_1111u8, true);
        let mut factory = InstructionInfoFactory::new();

        for (ord, ins) in insns.iter().enumerate() {
            let b = starts.partition_point(|&s| s <= ins.ip()).saturating_sub(1);
            in_entry &= b == 0;
            if ins.flow_control() != FlowControl::Next
                && let Some(sp) = track.at(ord)
            {
                out.sp_at_call.insert(ins.ip(), sp);
            }
            if crate::abi::ptr() == 8
                && ins.flow_control() == FlowControl::Next
                && let (Some(sp), Some(behind)) = (track.at(ord), track.at(ord + 1))
                && sp != behind
                && !out.saves.contains(&ins.ip())
            {
                out.sp_behind.insert(ins.ip(), behind);
            }
            out.record_insn(ins, ord, in_entry, abi_unmodified, &mut env);
            // `idiv` writes `rdx` without naming it.
            for used in factory.info(ins).used_registers() {
                let reads = matches!(used.access(), OpAccess::Read | OpAccess::CondRead);
                let place = ABI_ARGS.iter().position(|&reg| reg == used.register().full_register());
                abi_unmodified &= !place.filter(|_| !reads).map_or(0, |place| 1u8 << place);
            }
            in_entry &= ins.flow_control() == FlowControl::Next;
        }
        let taken = |(ord, ins): (usize, &Instruction)| {
            let takes = ins.mnemonic() == Mnemonic::Lea && ins.memory_index() == Register::None;
            takes.then(|| out.norm_by_ip.get(&ins.ip()).map(|&norm| (ord, norm))).flatten()
        };
        let taken = insns.iter().enumerate().filter_map(taken).collect();
        out.through = crate::stack_args::chosen::loads(code, &taken);
        out.aside = crate::wide_slots::put_aside(image, &insns, &out.norm_by_ip, &sig.float_params);
        for at in out.aside.keys() {
            env.whole.remove(at);
        }
        out.passed = crate::i386::passed::Passed::read(image, code, &track, &out.saves, &|callee| {
            crate::i386::passed::taken_by(image, callee, &crate::sig::fn_sig(image, callee))
        });
        for slot in out.passed.slots(frame_sp) {
            out.slots.entry(slot.offset).or_insert(slot);
        }
        out.finalize_overlaps_and_spills(env.any_indexed, &env.whole);
        // Behind the search for overlaps: the store changes all 16 bytes.
        for at in out.aside.keys() {
            if let Some(slot) = out.slots.get_mut(at) {
                slot.holds_number();
            }
        }
        out
    }

    fn record_insn(
        &mut self,
        ins: &Instruction,
        ord: usize,
        in_entry: bool,
        abi_unmodified: u8,
        env: &mut ScanEnv<'_>,
    ) {
        let (m, dst_k) = (ins.mnemonic(), ins.op0_kind());
        // `lea rsp, [rsp-16]` opens the frame and takes no address.
        let moves_sp =
            dst_k == OpKind::Register && ins.op0_register().full_register() == Register::RSP && m != Mnemonic::Push;
        if moves_sp || self.saves.contains(&ins.ip()) {
            return;
        }
        if uses_rsp(ins, env.rbp_sp)
            && let Some(sp) = env.track.at(ord)
        {
            let norm = sp - env.frame_sp;
            self.rsp_by_ip.insert(ins.ip(), norm);
            self.take_address(norm);
        }
        let has_mem = (0..ins.op_count()).any(|k| ins.op_kind(k) == OpKind::Memory);
        if !has_mem || ins.is_ip_rel_memory_operand() || m == Mnemonic::Pop {
            return;
        }
        if self.arg_by_ip.contains_key(&ins.ip()) {
            return;
        }
        let base = ins.memory_base().full_register();
        let from_entry = env
            .track
            .place(ord, ins)
            .or_else(|| (base == Register::RSP).then(|| crate::stack_pointer::displacement(ins) + env.frame_sp));
        // The return address and what stands below it are no locals.
        let above = |at: i64| at >= crate::abi::ptr() || crate::stack_pointer::displacement(ins) < 0;
        let Some(norm) = from_entry.filter(|&at| base == Register::RSP || above(at)).map(|at| at - env.frame_sp) else {
            return;
        };
        if ins.memory_index() != Register::None {
            env.any_indexed = true;
            self.indexed_by_ip.insert(ins.ip(), norm);
            self.take_address(norm);
            return;
        }
        self.norm_by_ip.insert(ins.ip(), norm);
        let sz = ins.memory_size().size();
        let is_w = dst_k == OpKind::Memory && !matches!(m, Mnemonic::Cmp | Mnemonic::Test | Mnemonic::Push);
        if m != Mnemonic::Lea && sz == 16 {
            env.whole.insert(norm);
        }
        let sl = self.slots.entry(norm).or_insert_with(|| StackSlot::at(norm));
        if m == Mnemonic::Lea {
            sl.addr_taken = true;
            return;
        }
        sl.max_width = sl.max_width.max(u8::try_from(sz).unwrap_or(16));
        sl.widths_mask |= width_bit(sz);
        if is_w {
            sl.writes += 1;
            if in_entry
                && sl.writes == 1
                && sz == 8
                && ins.op1_kind() == OpKind::Register
                && let Some(ak) = ABI_ARGS.iter().position(|&r| r == ins.op1_register().full_register())
                && (abi_unmodified & (1u8 << ak)) != 0
            {
                sl.entry_arg_write = Some((ord, ak));
            }
        } else {
            sl.reads += 1;
            sl.first_read_ord.get_or_insert(ord);
        }
    }

    fn take_address(&mut self, norm: i64) {
        let slot = self.slots.entry(norm).or_insert_with(|| StackSlot::at(norm));
        slot.addr_taken = true;
    }

    fn finalize_overlaps_and_spills(&mut self, any_indexed: bool, whole: &BTreeSet<i64>) {
        self.split = crate::wide_slots::split(&mut self.slots, whole);
        let keys: Vec<(i64, i64)> = self.slots.values().map(|s| (s.offset, i64::from(s.max_width.max(1)))).collect();
        for &(oa, wa) in &keys {
            for &(ob, wb) in &keys {
                if oa != ob
                    && oa < ob + wb
                    && ob < oa + wa
                    && let Some(sl) = self.slots.get_mut(&oa)
                {
                    sl.overlapping = true;
                }
            }
        }
        let any_addr_taken = self.slots.values().any(|s| s.addr_taken);
        if !self.sp_exact || any_indexed || any_addr_taken {
            return;
        }
        for sl in self.slots.values() {
            if !sl.overlapping
                && !sl.addr_taken
                && sl.widths_mask == 8
                && sl.writes == 1
                && sl.reads >= 1
                && let Some((w_ord, ak)) = sl.entry_arg_write
                && sl.first_read_ord.is_some_and(|r_ord| r_ord > w_ord)
            {
                self.spill_to_arg.insert(sl.offset, format!("arg_{ak}"));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::StackFrame;
    use crate::image::{Image, Segment};
    use crate::sig::fn_sig;

    #[test]
    fn distinguishes_immutable_param_spill_from_address_taken_rsp_slot() {
        let mut data = vec![0u8; 0x100];
        let f1: &[u8] = &[
            0x48, 0x83, 0xec, 0x18, 0x48, 0x89, 0x7c, 0x24, 0x08, 0x48, 0x8b, 0x44, 0x24, 0x08, 0x48, 0x83, 0xc4, 0x18,
            0xc3,
        ];
        data[..f1.len()].copy_from_slice(f1);
        let f2: &[u8] = &[
            0x48, 0x83, 0xec, 0x18, 0x48, 0x89, 0x7c, 0x24, 0x08, 0x48, 0x89, 0xe7, 0x48, 0x8b, 0x44, 0x24, 0x08, 0x48,
            0x83, 0xc4, 0x18, 0xc3,
        ];
        data[0x40..0x40 + f2.len()].copy_from_slice(f2);
        let img = Image {
            data,
            segments: vec![Segment { va: 0x1000, offset: 0, size: 0x100 }],
            functions: vec![0x1000..0x1000 + f1.len() as u64, 0x1040..0x1040 + f2.len() as u64],
            pointers: Vec::new(),
            imports: Vec::new(),
            symbols: Vec::new(),
            metadata: crate::image_format::Metadata::default(),
        };
        let r1 = 0x1000..0x1000 + f1.len() as u64;
        let sf1 = StackFrame::analyze(&img, &r1, &fn_sig(&img, &r1), &[]);
        assert_eq!(sf1.spill_to_arg.get(&8).map(String::as_str), Some("arg_0"));

        let r2 = 0x1040..0x1040 + f2.len() as u64;
        let sf2 = StackFrame::analyze(&img, &r2, &fn_sig(&img, &r2), &[]);
        assert!(sf2.rsp_by_ip.contains_key(&0x1049) && !sf2.spill_to_arg.contains_key(&8));
    }
}
