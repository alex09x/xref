/*
 * xref — Ultra blazing fast cross-references of an x86-64 ELF binary
 * Copyright (c) 2026 Alexander Panasenko
 *
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Machine-level CFG & GPR liveness foundation (`SsaGraph`) for intra-procedural Def-Use Webs.

use std::collections::{HashMap, HashSet};
use std::ops::Range;

use iced_x86::{ConditionCode, FlowControl, Instruction, InstructionInfoFactory, Mnemonic, OpAccess, OpKind, Register};

use crate::call_floats::{CallFloats, Left};
use crate::caller_ret::CallerRetStats;
use crate::expr::{CALLEE_SAVED, IGNORED};
use crate::graph::call_target;
use crate::image::Image;
use crate::runtime::RuntimeMap;
use crate::scan::decode;
use crate::sig::{FnSig, zero_idiom_reg};
use crate::tables::{Table, arms_within};

mod wiring;

pub const GPRS: [Register; 15] = [
    Register::RAX,
    Register::RCX,
    Register::RDX,
    Register::RBX,
    Register::RBP,
    Register::RSI,
    Register::RDI,
    Register::R8,
    Register::R9,
    Register::R10,
    Register::R11,
    Register::R12,
    Register::R13,
    Register::R14,
    Register::R15,
];

/// The registers a call changes, as `GPRS` bits, in the convention this run reads code with:
/// `rsi` and `rdi` survive a call in Windows x64 code (#301).
pub fn scratch_mask() -> u16 {
    crate::abi::VOLATILE.iter().filter_map(|&register| gpr_idx(register)).fold(0, |mask, index| mask | (1 << index))
}

/// The registers, as `GPRS` bits, that a call of `target` can change: what the function and those it
/// calls write and do not give back. Compilers rely on it (GCC's `-fipa-ra`), and so do callers of
/// assembler routines (#482). The convention's own set for a callee that is not known.
pub fn call_changes(image: &Image, target: Option<u64>) -> u16 {
    let Some(start) = target else { return scratch_mask() };
    let known = image.metadata.gpr_changes.lock().ok().and_then(|map| map.get(&start).copied());
    known.unwrap_or_else(|| {
        let mut changes = Changes { image, path: Vec::new(), known: HashMap::new(), cut: false };
        let mask = changes.by(target) & scratch_mask();
        if let Ok(mut map) = image.metadata.gpr_changes.lock() {
            map.insert(start, mask);
        }
        mask
    })
}

/// The walk behind [`call_changes`], two callees deep.
struct Changes<'a> {
    image: &'a Image,
    /// The functions from the callee to the one that is read now.
    path: Vec<u64>,
    /// What is known of each function at each depth.
    known: HashMap<(u64, usize), u16>,
    /// A recursive call was left out: the function it goes to adds its own changes.
    cut: bool,
}

impl Changes<'_> {
    fn by(&mut self, target: Option<u64>) -> u16 {
        let (image, depth) = (self.image, self.path.len());
        let Some(f) = target.and_then(|t| image.function_at(t).filter(|f| f.start == t)) else { return u16::MAX };
        if self.path.contains(&f.start) {
            self.cut = true;
            return 0;
        }
        if let Some(&mask) = self.known.get(&(f.start, depth)) {
            return mask;
        }
        let Some(code) = image.code(&f).filter(|_| depth <= 2) else { return u16::MAX };
        let outer_cut = std::mem::take(&mut self.cut);
        self.path.push(f.start);
        let mask = self.in_code(&f, code);
        self.path.pop();
        if !self.cut {
            self.known.insert((f.start, depth), mask);
        }
        self.cut |= outer_cut;
        mask
    }

    fn in_code(&mut self, f: &Range<u64>, code: &[u8]) -> u16 {
        let mut insns = Vec::new();
        decode(code, f.start, |ins| insns.push(*ins));
        let saves = crate::saves::of(&insns);
        let restores = insns.iter().filter(|ins| saves.contains(&ins.ip()) && ins.mnemonic() != Mnemonic::Push);
        let given_back =
            restores.filter_map(|ins| gpr_idx(ins.op0_register())).fold(0u16, |mask, bit| mask | (1 << bit));
        let tables = crate::tables::tables(self.image, f);
        let (mut mask, mut factory) = (0u16, InstructionInfoFactory::new());
        for ins in &insns {
            let leaves = match ins.flow_control() {
                FlowControl::Call | FlowControl::IndirectCall => true,
                FlowControl::UnconditionalBranch | FlowControl::ConditionalBranch => crate::listing::goes_out(ins, f),
                FlowControl::IndirectBranch => !tables.iter().any(|table| table.jumps_at(ins.ip())),
                FlowControl::Interrupt => return u16::MAX,
                _ => false,
            };
            mask |=
                if leaves { self.by(call_target(self.image, ins)) } else { crate::saves::written(&mut factory, ins) };
        }
        mask & !given_back
    }
}

pub fn gpr_idx(reg: Register) -> Option<usize> {
    let full = reg.full_register();
    GPRS.iter().position(|&r| r == full)
}

#[derive(Clone, Copy, Default)]
#[allow(clippy::struct_excessive_bools)] // What one instruction does, each fact on its own.
pub struct RawRw {
    pub reads: u16,
    pub writes: u16,
    pub clobbers: u16,
    pub read_bytes: [u8; 15],
    pub write_bytes: u8,
    pub is_zero: bool,
    /// It writes the second byte of a register, `ah`.
    pub high: bool,
    pub mem_rw: (bool, bool),
    pub flag_rw: (bool, bool),
    pub is_frame_skip: bool,
    /// The base register of its memory operand is an offset (`type_prop::is_offset`).
    pub offset_base: bool,
}

pub struct SsaGraph {
    pub insns: Vec<Instruction>,
    pub rws: Vec<RawRw>,
    pub block_of: Vec<usize>,
    pub block_ranges: Vec<Range<usize>>,
    pub succs: Vec<Vec<usize>>,
    pub live_out: Vec<u16>,
    pub call_arg_regs: Vec<Vec<Register>>,
    pub call_rdx_used: Vec<bool>,
    pub call_floats: HashMap<u64, CallFloats>,
    pub fpu: Option<crate::fpu::Stack>,
    /// Some return path leaves a byte in `al` above which nothing is set: the result is that byte.
    pub returns_byte: bool,
    /// What the function leaves in `xmm0`.
    pub left: Left,
    pub rdx_returned: bool,
}

/// Whether the code reads the flags that the first of `insns` sets.
fn are_flags_read(insns: &[Instruction]) -> bool {
    let Some((first, behind)) = insns.split_first() else { return false };
    let next = behind.iter().find(|ins| crate::bit_ops::reads_flags(ins) || crate::bit_ops::changes_flags(ins));
    crate::bit_ops::changes_flags(first) && next.is_some_and(crate::bit_ops::reads_flags)
}

fn classify_rw(
    factory: &mut InstructionInfoFactory,
    ins: &Instruction,
    in_pro: &mut bool,
    uses_fp: bool,
    saves: &HashSet<u64>,
) -> RawRw {
    let (m, dst) = (ins.mnemonic(), ins.op0_register().full_register());
    let is_pro_push = m == Mnemonic::Push
        && *in_pro
        && ins.op0_kind() == OpKind::Register
        && (CALLEE_SAVED.contains(&dst) || dst == Register::RAX);
    let is_sp_adj =
        m == Mnemonic::Pop || (matches!(m, Mnemonic::Add | Mnemonic::Sub | Mnemonic::Lea) && dst == Register::RSP);
    if IGNORED.contains(&m)
        || crate::scan::is_filler(ins)
        || saves.contains(&ins.ip())
        || (m == Mnemonic::Mov && dst == Register::RBP && ins.op1_register().full_register() == Register::RSP)
        || is_pro_push
        || is_sp_adj
    {
        *in_pro &= !is_sp_adj;
        return RawRw { is_frame_skip: true, ..RawRw::default() };
    }
    *in_pro = false;
    if let Some(zr) = zero_idiom_reg(ins)
        && let Some(g) = gpr_idx(zr)
    {
        // `xor al, al` leaves the rest of `rax`.
        let size = u8::try_from(ins.op0_register().size()).unwrap_or(8);
        let (write_bytes, is_zero) = if size < 4 { (size, false) } else { (8, true) };
        let high = crate::widths::is_high(ins.op0_register());
        return RawRw { writes: 1 << g, write_bytes, is_zero, high, flag_rw: (false, true), ..RawRw::default() };
    }
    let reads_cf = ins.condition_code() != ConditionCode::None || matches!(m, Mnemonic::Sbb | Mnemonic::Adc);
    let keeps_flags = crate::expr::MOVES.contains(&m) || crate::carry_alu::KEEPS_CF.contains(&m);
    let mut out =
        RawRw { flag_rw: (reads_cf, !keeps_flags && ins.condition_code() == ConditionCode::None), ..RawRw::default() };
    for u in factory.info(ins).used_registers() {
        let r = u.register();
        if uses_fp && r.full_register() == Register::RBP {
            continue;
        }
        let Some(g) = gpr_idx(r) else { continue };
        // `lea ecx, [rdi+rdi*2]` takes the low half of the sum, which comes from the low half of `rdi`.
        let size = if m == Mnemonic::Lea { r.size().min(ins.op0_register().size()) } else { r.size() };
        let sz = u8::try_from(size).unwrap_or(8);
        let acc = u.access();
        if matches!(
            acc,
            OpAccess::Read | OpAccess::CondRead | OpAccess::ReadWrite | OpAccess::ReadCondWrite | OpAccess::CondWrite
        ) {
            out.reads |= 1 << g;
            // `ah` is the upper byte of `ax`.
            out.read_bytes[g] = out.read_bytes[g].max(if crate::widths::is_high(r) { 2 } else { sz });
        }
        if matches!(acc, OpAccess::Write | OpAccess::CondWrite | OpAccess::ReadWrite | OpAccess::ReadCondWrite) {
            out.writes |= 1 << g;
            out.write_bytes = out.write_bytes.max(sz);
            out.high |= crate::widths::is_high(r);
        }
    }
    if let Some(g) = crate::sig::sets_anew(ins).filter(|_| ins.op0_register().size() >= 4).and_then(gpr_idx) {
        out.reads &= !(1 << g);
    }
    if m == Mnemonic::Cbw
        || (matches!(m, Mnemonic::Div | Mnemonic::Idiv) && ins.op_count() == 1 && out.write_bytes == 1)
    {
        (out.reads, out.read_bytes[0], out.writes, out.write_bytes) =
            (out.reads | 1, out.read_bytes[0].max(1), out.writes | 1, 2);
    }
    out.is_zero =
        m == Mnemonic::Mov && ins.op0_register().size() >= 4 && crate::scan::immediates(ins).next() == Some(0);
    let has_mem = (0..ins.op_count()).any(|k| ins.op_kind(k) == OpKind::Memory);
    // `mul byte ptr [rdi]` and `push [rdi]` only read their one operand.
    let takes = matches!(
        m,
        Mnemonic::Mul
            | Mnemonic::Imul
            | Mnemonic::Div
            | Mnemonic::Idiv
            | Mnemonic::Push
            | Mnemonic::Call
            | Mnemonic::Jmp
    );
    let writes_mem =
        ins.op0_kind() == OpKind::Memory && !takes && !matches!(m, Mnemonic::Cmp | Mnemonic::Test | Mnemonic::Lea);
    let reads_mem =
        has_mem && m != Mnemonic::Lea && (!writes_mem || (ins.op_count() > 1 && ins.op1_kind() == OpKind::Memory));
    out.mem_rw = (reads_mem, writes_mem);
    out
}

impl SsaGraph {
    pub fn build(
        image: &Image,
        runtime: &RuntimeMap,
        function: &Range<u64>,
        sig: &FnSig,
        jt: &[Table],
        caller_st: CallerRetStats,
        rax_unused: bool,
    ) -> Option<Self> {
        let bytes = image.code(function)?;
        let mut leaders = arms_within(jt, function);
        leaders.insert(function.start);
        let mut insns = Vec::new();
        decode(bytes, function.start, |ins| {
            if let Some(t) = crate::scan::target_within(ins, function) {
                leaders.insert(t);
            }
            let nr_call = matches!(ins.flow_control(), FlowControl::Call | FlowControl::IndirectCall)
                && call_target(image, ins).is_some_and(|ct| crate::callee_meta::is_target_noreturn(image, runtime, ct));
            if nr_call
                || !matches!(ins.flow_control(), FlowControl::Next | FlowControl::Call | FlowControl::IndirectCall)
            {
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
        let starts: Vec<u64> = leaders.into_iter().collect();
        let b_cnt = starts.len();
        let mut block_of = vec![0usize; insns.len()];
        let mut block_ranges: Vec<Range<usize>> = vec![0..0; b_cnt];
        let saves = crate::prologue::Prologue::read(&insns).saves;
        let mut rws = Vec::with_capacity(insns.len());
        let (mut factory, mut in_pro) = (InstructionInfoFactory::new(), true);
        for (i, ins) in insns.iter().enumerate() {
            let b = starts.partition_point(|&s| s <= ins.ip()).saturating_sub(1);
            block_of[i] = b;
            if block_ranges[b].is_empty() && (i == 0 || block_of[i - 1] != b) {
                block_ranges[b] = i..i + 1;
            } else {
                block_ranges[b].end = i + 1;
            }
            let table = jt.iter().any(|table| table.loads_at(ins.ip()) || table.jumps_at(ins.ip()));
            let offset_base = table || crate::type_prop::is_offset(image, ins, ins.memory_base().full_register());
            let rw = classify_rw(&mut factory, ins, &mut in_pro, sig.uses_fp, &saves);
            rws.push(RawRw { offset_base, ..rw });
        }
        let rdx_returned = if caller_st.direct_callers > 0 && !caller_st.unknown_callers {
            // GCC keeps a value there over the call of a function that leaves the register alone.
            caller_st.rdx_readers > 0 && call_changes(image, Some(function.start)) & (1 << 2) != 0
        } else {
            block_ranges.iter().any(|rng| {
                insns.get(rng.end.saturating_sub(1)).is_some_and(|l| l.flow_control() == FlowControl::Return)
                    && rng.clone().any(|i| {
                        (rws[i].writes & (1 << 2)) != 0
                            && !rws[i].is_zero
                            && !matches!(insns[i].flow_control(), FlowControl::Call | FlowControl::IndirectCall)
                            // A division leaves its remainder there, whether the code wants it or not, and
                            // `or edx, eax; jne` computes for the flags.
                            && !matches!(insns[i].mnemonic(), Mnemonic::Div | Mnemonic::Idiv)
                            && !are_flags_read(&insns[i..rng.end])
                            && (i + 1..rng.end).all(|k| {
                                (rws[k].reads & (1 << 2)) == 0
                                    && (rws[k].writes & (1 << 2)) == 0
                                    && !matches!(insns[k].flow_control(), FlowControl::Call | FlowControl::IndirectCall)
                            })
                    })
            })
        };
        let n_ins = insns.len();
        let mut graph = Self {
            insns,
            rws,
            block_of,
            block_ranges,
            succs: vec![Vec::new(); b_cnt],
            live_out: Vec::new(),
            call_arg_regs: vec![Vec::new(); n_ins],
            call_rdx_used: vec![false; n_ins],
            call_floats: HashMap::new(),
            fpu: None,
            returns_byte: false,
            left: Left::default(),
            rdx_returned,
        };
        let ret_info = (rax_unused, caller_st.ret_rax_bytes());
        graph.wire_calls_and_succs((image, runtime), function, sig, jt, &starts, ret_info);
        graph.live_out = compute_liveness(&graph.rws, &graph.block_ranges, &graph.succs);
        Some(graph)
    }
}

fn compute_liveness(rws: &[RawRw], block_ranges: &[Range<usize>], succs: &[Vec<usize>]) -> Vec<u16> {
    let b_cnt = block_ranges.len();
    let (mut use_b, mut def_b) = (vec![0u16; b_cnt], vec![0u16; b_cnt]);
    for (b, rng) in block_ranges.iter().enumerate() {
        for i in rng.clone() {
            use_b[b] |= rws[i].reads & !def_b[b];
            def_b[b] |= rws[i].writes | rws[i].clobbers;
        }
    }
    let (mut live_in, mut live_out, mut changed) = (vec![0u16; b_cnt], vec![0u16; b_cnt], true);
    while changed {
        changed = false;
        for b in (0..b_cnt).rev() {
            let out = succs[b].iter().fold(0u16, |acc, &s| acc | live_in[s]);
            let inp = use_b[b] | (out & !def_b[b]);
            if out != live_out[b] || inp != live_in[b] {
                (live_out[b], live_in[b], changed) = (out, inp, true);
            }
        }
    }
    live_out
}
