/*
 * XRef — the calls of a function in its control flow graph: what they read, write and leave alone
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! The registers that each call takes and changes, and the blocks that can run after each block.

use std::ops::Range;

use iced_x86::{FlowControl, Instruction, OpKind, Register};

use super::{RawRw, SsaGraph, call_changes, gpr_idx, scratch_mask};
use crate::call_floats::Blocks;
use crate::call_regs::{AtCall, Imports, code_of, in_a_row};
use crate::expr::ABI_ARGS;
use crate::graph::call_target;
use crate::image::Image;
use crate::import_arity::import_registers;
use crate::listing::{is_call, is_conditional_tail_call};
use crate::runtime::{RuntimeFn, RuntimeMap};
use crate::scan::branch_target;
use crate::sig::{FnSig, call_reads_rdx, fn_sig};
use crate::tables::Table;

fn resolve_call_regs(
    (image, imports): (&Image, &Imports<'_>),
    runtime: &RuntimeMap,
    sig: &FnSig,
    ins: &Instruction,
    (active_abi, killed_abi): (u8, u8),
    at_call: AtCall,
) -> Vec<Register> {
    // Only a function that one file has for itself takes `eax` in 32-bit code, and it shows that.
    let by_rule = |reg: Register| crate::abi::ptr() == 8 || reg != Register::RAX;
    let ct = call_target(image, ins);
    let rt_arity = ct.and_then(|t| runtime.get(t)).and_then(RuntimeFn::arity);
    let imp_name = ct.and_then(|t| runtime.label(image, t)).or_else(|| imports.name(ins));
    if let Some(arity) = rt_arity.or_else(|| imp_name.and_then(import_registers)) {
        return ABI_ARGS[..arity].to_vec();
    }
    if let Some(cf) = code_of(image, ins) {
        let csig = fn_sig(image, &cf);
        let clobbers = call_changes(image, Some(cf.start));
        let changes = |reg: Register| gpr_idx(reg).is_none_or(|g| clobbers & (1 << g) != 0);
        if csig.exact {
            return csig.regs;
        }
        return ABI_ARGS
            .into_iter()
            .enumerate()
            // A register that the code has set and used itself is no argument the callee shows. Nor is one
            // that the callee neither reads nor changes: the code can have set it for what comes behind.
            .filter(|&(i, r)| csig.regs.contains(&r) || (by_rule(r) && (at_call.set & (1 << i)) != 0 && changes(r)))
            .map(|(_, r)| r)
            .collect();
    }
    let callee_reg = (ins.op0_kind() == OpKind::Register).then(|| ins.op0_register().full_register());
    let target_reg =
        callee_reg.or_else(|| (ins.op0_kind() == OpKind::Memory).then(|| ins.memory_base().full_register()));
    let target_abi_idx =
        target_reg.and_then(|tr| ABI_ARGS.iter().position(|&r| r == tr)).filter(|&k| (killed_abi & (1 << k)) == 0);
    ABI_ARGS
        .into_iter()
        .enumerate()
        .filter(|&(i, r)| {
            // `mov esi, 42; call rdi`: the function gets its own address, and 42 behind it.
            if i == 0 && Some(r) == callee_reg && at_call.set & !1 != 0 {
                return true;
            }
            Some(r) != callee_reg
                && by_rule(r)
                && at_call.table & (1 << i) == 0
                && ((active_abi & (1 << i)) != 0
                    || (sig.regs.contains(&r)
                        && (killed_abi & (1 << i)) == 0
                        && Some(r) != target_reg
                        && (target_abi_idx.is_some_and(|tk| i < tk) || (at_call.passed & (1 << i)) != 0)))
        })
        .map(|(_, r)| r)
        .collect()
}

/// Whether the number in the xmm register of the place of `reg` is the argument there: Windows x64 gives
/// each argument the register of its place, so a number in `xmm0` leaves nothing in `rcx`.
fn is_number_place(image: &Image, ins: &Instruction, reg: Register, active: u8, floats: u8) -> bool {
    let place = ABI_ARGS.iter().position(|&arg| arg == reg).unwrap_or(0);
    crate::abi::shadow() > 0
        && active & (1 << place) == 0
        && floats & (1 << place) != 0
        && code_of(image, ins).is_none()
}

/// The registers of `cregs` that the call `ins` takes for certain, as `GPRS` bits. A callee whose own
/// calls are not all known can seem to take one that nothing has set for it.
fn certain_reads(image: &Image, ins: &Instruction, cregs: &[Register], at_call: AtCall) -> u16 {
    let callee = code_of(image, ins).map(|cf| fn_sig(image, &cf));
    let known = callee.as_ref().is_none_or(|sig| sig.exact);
    let passed = at_call.set | at_call.passed | callee.map_or(0, |sig| sig.certain);
    let certain = |&(ak, reg): &(usize, &Register)| cregs.contains(reg) && (known || passed & (1 << ak) != 0);
    let taken = ABI_ARGS.iter().enumerate().filter(certain);
    taken.filter_map(|(_, &reg)| gpr_idx(reg)).fold(0, |mask, g| mask | 1 << g)
}

/// Whether `ins` leaves the function for another one.
fn is_tail_jump(ins: &Instruction, function: &Range<u64>, jt: &[Table]) -> bool {
    let fc = ins.flow_control();
    matches!(fc, FlowControl::UnconditionalBranch | FlowControl::IndirectBranch)
        && !jt.iter().any(|t| t.jumps_at(ins.ip()))
        && (is_call(ins, function) || fc == FlowControl::IndirectBranch)
        || is_conditional_tail_call(ins, function)
}

impl SsaGraph {
    /// The blocks that can run after each block.
    fn successors(
        &self,
        (image, runtime): (&Image, &RuntimeMap),
        function: &Range<u64>,
        jt: &[Table],
        starts: &[u64],
    ) -> Vec<Vec<usize>> {
        let idx_of = |addr: u64| starts.binary_search(&addr).ok();
        let mut succs = vec![Vec::new(); starts.len()];
        for (b, rng) in self.block_ranges.iter().enumerate() {
            let next = (b + 1 < starts.len()).then_some(b + 1);
            for ins in &self.insns[rng.clone()] {
                match ins.flow_control() {
                    FlowControl::ConditionalBranch => {
                        succs[b].extend(branch_target(ins).and_then(idx_of));
                        succs[b].extend(next);
                    }
                    FlowControl::UnconditionalBranch | FlowControl::IndirectBranch => {
                        if let Some(tbl) = jt.iter().find(|t| t.jumps_at(ins.ip())) {
                            succs[b].extend(tbl.arms.iter().filter_map(|&a| idx_of(a)));
                        } else if !is_tail_jump(ins, function, jt) {
                            succs[b].extend(branch_target(ins).and_then(idx_of));
                        }
                    }
                    _ => {}
                }
            }
            let runs_on = rng.clone().last().is_some_and(|l| match self.insns[l].flow_control() {
                FlowControl::Next => true,
                FlowControl::Call | FlowControl::IndirectCall => !call_target(image, &self.insns[l])
                    .is_some_and(|ct| crate::callee_meta::is_target_noreturn(image, runtime, ct)),
                _ => false,
            });
            succs[b].extend(next.filter(|_| runs_on));
        }
        succs
    }

    /// The calls that leave nothing in `rax`: those that return their result in `xmm0` or `st(0)`.
    fn leave_no_rax(
        &self,
        blocks: Blocks<'_>,
        call_floats: &std::collections::HashMap<u64, crate::call_floats::CallFloats>,
        fpu: Option<&crate::fpu::Stack>,
    ) -> Vec<bool> {
        let returns_float = |at: usize| {
            let ins = &self.insns[at];
            matches!(ins.flow_control(), FlowControl::Call | FlowControl::IndirectCall)
                && (call_floats.get(&ins.ip()).is_some_and(|call| call.result.is_some())
                    || fpu.is_some_and(|stack| stack.has_result(ins.ip())))
        };
        let mut no_rax = vec![false; self.insns.len()];
        for (b, range) in self.block_ranges.iter().enumerate() {
            for at in range.clone().filter(|&at| returns_float(at)) {
                no_rax[at] = !blocks.reads_rax(b, at);
            }
        }
        no_rax
    }

    pub(super) fn wire_calls_and_succs(
        &mut self,
        (image, runtime): (&Image, &RuntimeMap),
        function: &Range<u64>,
        sig: &FnSig,
        jt: &[Table],
        starts: &[u64],
        (rax_unused, ret_rax_bytes): (bool, u8),
    ) {
        let b_cnt = starts.len();
        let unreferenced_abi = ABI_ARGS.iter().enumerate().fold(0u8, |acc, (ak, &areg)| {
            acc | u8::from(gpr_idx(areg).is_some_and(|g| self.rws.iter().all(|rw| (rw.reads & (1 << g)) == 0))) << ak
        });
        self.succs = self.successors((image, runtime), function, jt, starts);
        let leaves = |ins: &Instruction| is_tail_jump(ins, function, jt);
        let calls = |ins: &Instruction| matches!(ins.flow_control(), FlowControl::Call | FlowControl::IndirectCall);
        let all: Vec<usize> =
            (0..self.insns.len()).filter(|&i| calls(&self.insns[i]) || leaves(&self.insns[i])).collect();
        let imports = Imports::new(image, &self.insns);
        let blocks = Blocks { insns: &self.insns, ranges: &self.block_ranges, succs: &self.succs };
        let call_floats = crate::call_floats::read((image, runtime), blocks, &sig.float_params, &leaves);
        let fpu = crate::fpu::stack(image, function, &self.insns, jt);
        let no_rax = self.leave_no_rax(blocks, &call_floats, fpu.as_ref());
        self.returns_byte = crate::byte_result::is_left_in_al(image, blocks, &no_rax);
        self.left = crate::call_floats::left(blocks, &call_floats, fpu.as_ref());
        let rax_unused = rax_unused || fpu.as_ref().is_some_and(|stack| stack.returns);
        self.fpu = fpu;
        let ret_rax_bytes = if self.returns_byte { 1 } else { ret_rax_bytes };
        let mut at_calls = crate::call_regs::at_calls(&self.insns, &self.block_ranges, &self.succs, &all);
        for (at, passed) in crate::pascal::handed_on::args(image, function, &self.insns, 0) {
            at_calls.entry(at).or_default().passed |= passed;
        }
        // What each instruction reads for certain: a callee whose own calls are not all known can seem to
        // take a register that nothing has set for it.
        let mut firm: Vec<u16> = self.rws.iter().map(|rw| rw.reads).collect();
        let own_reads = firm.clone();
        let (mut in_active, mut in_killed) = (vec![0u8; b_cnt], vec![0u8; b_cnt]);
        let (mut first_pass, mut changed) = (true, true);
        while changed {
            changed = false;
            for (b, rng) in self.block_ranges.iter().enumerate() {
                let (mut active_abi, mut killed_abi) = (in_active[b], in_killed[b]);
                for i in rng.clone() {
                    if !matches!(self.insns[i].flow_control(), FlowControl::Call | FlowControl::IndirectCall) {
                        for (ak, &areg) in ABI_ARGS.iter().enumerate() {
                            if gpr_idx(areg).is_some_and(|g| (self.rws[i].writes & (1 << g)) != 0) {
                                (active_abi, killed_abi) = (active_abi | (1 << ak), killed_abi | (1 << ak));
                            }
                        }
                    }
                    let (ins, fc) = (&self.insns[i], self.insns[i].flow_control());
                    let is_tail = is_tail_jump(ins, function, jt);
                    if matches!(fc, FlowControl::Call | FlowControl::IndirectCall) || is_tail {
                        let mut at_call = at_calls.get(&i).copied().unwrap_or_default();
                        at_call.passed |= unreferenced_abi;
                        let mut cregs =
                            resolve_call_regs((image, &imports), runtime, sig, ins, (active_abi, killed_abi), at_call);
                        let floats = call_floats.get(&ins.ip()).map_or(0, |call| call.args);
                        cregs.retain(|&reg| !is_number_place(image, ins, reg, active_abi, floats));
                        if crate::abi::ptr() == 8 && imports.is_unknown(ins) {
                            cregs = in_a_row(&cregs, if crate::abi::shadow() > 0 { floats } else { 0 });
                        }
                        for &cr in &cregs {
                            if let Some(g) = gpr_idx(cr) {
                                (self.rws[i].reads, self.rws[i].read_bytes[g]) = (self.rws[i].reads | (1 << g), 8);
                            }
                        }
                        firm[i] = own_reads[i] | certain_reads(image, ins, &cregs, at_call);
                        self.call_arg_regs[i] = cregs;
                        if !is_tail {
                            let is_nr = call_target(image, ins)
                                .is_some_and(|ct| crate::callee_meta::is_target_noreturn(image, runtime, ct));
                            let callee = call_target(image, ins);
                            let clobbers = call_changes(image, callee);
                            // A callee that leaves `rdx` alone returns nothing in it.
                            let rdx_used = !is_nr
                                && clobbers & (1 << 2) != 0
                                && call_reads_rdx(image, function, callee, ins.next_ip());
                            let rax = u16::from(!no_rax[i]);
                            let ret_writes = if is_nr { 0 } else { rax | if rdx_used { 1u16 << 2 } else { 0 } };
                            (self.rws[i].writes, self.rws[i].clobbers, self.rws[i].write_bytes) =
                                (ret_writes & clobbers, clobbers, 8);
                            self.call_rdx_used[i] = rdx_used;
                            let lost =
                                |&(_, &reg): &(usize, &Register)| gpr_idx(reg).is_none_or(|g| clobbers & (1 << g) != 0);
                            killed_abi |= ABI_ARGS.iter().enumerate().filter(lost).fold(0, |m, (ak, _)| m | (1 << ak));
                            active_abi = 0;
                        }
                    }
                    if fc == FlowControl::Return && first_pass {
                        if !rax_unused || self.rdx_returned {
                            (self.rws[i].reads, self.rws[i].read_bytes[0]) = (self.rws[i].reads | 1, ret_rax_bytes);
                        }
                        if self.rdx_returned {
                            (self.rws[i].reads, self.rws[i].read_bytes[2]) = (self.rws[i].reads | (1 << 2), 8);
                        }
                        firm[i] |= self.rws[i].reads;
                    }
                }
                for &s in &self.succs[b] {
                    if (in_active[s] | active_abi) != in_active[s] || (in_killed[s] | killed_abi) != in_killed[s] {
                        in_active[s] |= active_abi;
                        in_killed[s] |= killed_abi;
                        changed = true;
                    }
                }
            }
            first_pass = false;
        }
        self.call_floats = call_floats;
        self.limit_survivors(&firm);
    }

    /// A callee that leaves a scratch register alone lets a value live on in it (#482), but only when the
    /// code reads it there. Otherwise the register ends with the call, as the convention says.
    fn limit_survivors(&mut self, firm: &[u16]) {
        let calls = |ins: &Instruction| matches!(ins.flow_control(), FlowControl::Call | FlowControl::IndirectCall);
        let scratch = scratch_mask();
        let survives = |rw: &RawRw| scratch & !rw.clobbers != 0;
        if !self.insns.iter().zip(&self.rws).any(|(ins, rw)| calls(ins) && survives(rw)) {
            return;
        }
        let before = |rws: &[RawRw], i: usize, live: u16| (live & !(rws[i].writes | rws[i].clobbers)) | firm[i];
        let mut entry = vec![0u16; self.block_ranges.len()];
        let mut changed = true;
        while changed {
            changed = false;
            for b in (0..entry.len()).rev() {
                let after = self.succs[b].iter().fold(0, |live, &s| live | entry[s]);
                let live = self.block_ranges[b].clone().rev().fold(after, |live, i| before(&self.rws, i, live));
                (entry[b], changed) = (live, changed || live != entry[b]);
            }
        }
        for b in 0..entry.len() {
            let mut live = self.succs[b].iter().fold(0, |live, &s| live | entry[s]);
            for i in self.block_ranges[b].clone().rev() {
                let after = live;
                live = before(&self.rws, i, live);
                if calls(&self.insns[i]) {
                    self.rws[i].clobbers |= scratch & !after;
                }
            }
        }
    }
}
