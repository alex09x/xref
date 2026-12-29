/*
 * xref — Ultra blazing fast cross-references of an x86-64 ELF binary
 * Copyright (c) 2026 Alexander Panasenko
 *
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Interprocedural function signatures: CFG-aware parameter liveness (`rdi`..`r9`, `xmm0`..`xmm7`),
//! stack frame caller arguments (`arg7`..), standard import arities, two-register `(rax, rdx)`
//! returns and scalar floating-point returns in `xmm0`.

use std::collections::{BTreeMap, HashMap};
use std::ops::Range;
use std::sync::{Arc, RwLock};

use iced_x86::{ConditionCode, FlowControl, Instruction, InstructionInfoFactory, Mnemonic, OpAccess, OpKind, Register};

use crate::call_regs::Imports;
use crate::expr::ABI_ARGS;
use crate::graph::call_target;
use crate::image::Image;
pub use crate::import_arity::import_arity;
use crate::import_arity::import_registers;
use crate::listing::{is_call, is_conditional_tail_call};
use crate::prologue::Prologue;
use crate::scan::{branch_target, decode};
use crate::stack_args::StackArgs;
use crate::stack_pointer::Track;
use crate::tables::{arms_within, tables_with_exits};

mod callees;
mod float_ret;
mod reads;
pub mod xmm;
mod xmm_copies;
pub use callees::{least_args, most_args};
pub use reads::call_reads_rdx;
#[cfg(test)]
#[cfg(test)]
pub use reads::call_reads_reg;
pub use xmm::{FloatParam, FloatRet};

const ALL_ABI: u8 = 0b0011_1111;
const ALL_XMM: u8 = 0xff;

#[derive(Clone)]
pub struct FnSig {
    pub regs: Vec<Register>,
    /// The arguments that the caller leaves on the stack, and where the function reads them.
    pub stack: Arc<StackArgs>,
    pub uses_fp: bool,
    /// Whether all of its calls are known.
    pub exact: bool,
    /// Those of `regs` that it reads for certain, a bit for each place in `ABI_ARGS`. A call that is not known
    /// can seem to take the others.
    pub certain: u8,
    /// `xmm0`..`xmm7` read before written, in register order.
    pub float_params: Vec<FloatParam>,
    /// Scalar floating-point value in `xmm0` on every return path.
    pub float_ret: Option<FloatRet>,
}

pub fn has_frame_pointer(bytes: &[u8], start: u64) -> bool {
    let mut insns = Vec::new();
    decode(bytes, start, |ins| insns.push(*ins));
    Prologue::read(&insns).rbp_sp.is_some()
}

fn abi_bit(reg: Register) -> Option<u8> {
    ABI_ARGS.iter().position(|&r| r == reg).map(|idx| 1u8 << idx)
}

pub fn zero_idiom_reg(ins: &Instruction) -> Option<Register> {
    (matches!(ins.mnemonic(), Mnemonic::Xor | Mnemonic::Sub)
        && ins.op0_kind() == OpKind::Register
        && ins.op1_kind() == OpKind::Register
        && ins.op0_register() == ins.op1_register())
    .then(|| ins.op0_register().full_register())
}

/// The register that `ins` sets whatever it had: `xor eax, eax`, `sbb ecx, ecx` (the carry flag in each bit) and `or
/// edx, -1`.
pub fn sets_anew(ins: &Instruction) -> Option<Register> {
    let register = (ins.op0_kind() == OpKind::Register).then(|| ins.op0_register())?;
    let same = ins.mnemonic() == Mnemonic::Sbb
        && register.size() >= 4
        && ins.op1_kind() == OpKind::Register
        && ins.op1_register() == register;
    let ones = ins.mnemonic() == Mnemonic::Or
        && register.size() >= 4
        && crate::scan::immediates(ins)
            .next()
            .is_some_and(|value| value.trailing_ones() as usize >= register.size() * 8);
    zero_idiom_reg(ins).or_else(|| (same || ones).then(|| register.full_register()))
}

/// Per reachable block, the registers of `gen_read` not written on every path from the entry.
fn exposed_reads(gen_read: &[u8], kill_write: &[u8], succs: &[Vec<usize>], all: u8) -> Vec<u8> {
    let n = gen_read.len();
    let (mut in_written, mut reachable) = (vec![all; n], vec![false; n]);
    if n > 0 {
        (in_written[0], reachable[0]) = (0, true);
    }
    let mut changed = true;
    while changed {
        changed = false;
        for b in 0..n {
            if !reachable[b] {
                continue;
            }
            let out_w = in_written[b] | kill_write[b];
            for &s in &succs[b] {
                let next_in = if reachable[s] { in_written[s] & out_w } else { out_w };
                if !reachable[s] || next_in != in_written[s] {
                    (reachable[s], in_written[s], changed) = (true, next_in, true);
                }
            }
        }
    }
    (0..n).map(|b| if reachable[b] { gen_read[b] & !in_written[b] } else { 0 }).collect()
}

fn propagate_live_mask(gen_read: &[u8], kill_write: &[u8], succs: &[Vec<usize>]) -> u8 {
    exposed_reads(gen_read, kill_write, succs, ALL_ABI).into_iter().fold(0u8, |acc, e| acc | e)
}

/// The argument registers that a call of `target` can change.
fn changed_args(image: &Image, target: Option<u64>) -> u8 {
    let changes = crate::ssa_cfg::call_changes(image, target);
    let lost = |reg: Register| crate::ssa_cfg::gpr_idx(reg).is_none_or(|bit| changes & (1 << bit) != 0);
    ABI_ARGS.iter().enumerate().filter(|&(_, &reg)| lost(reg)).fold(0, |mask, (bit, _)| mask | (1 << bit))
}

/// The conditional moves since the flags were set: the register and the condition of each.
#[derive(Default)]
struct Moves(Vec<(Register, ConditionCode)>);

impl Moves {
    /// The argument registers that a conditional move `ins` reads and writes for certain. `cmovl rsi, rdx`
    /// can leave `rsi` as it was, so a read behind it reads the parameter too (#537). With `cmovge rsi, rcx`
    /// in front of it one of the two always writes.
    fn step(&mut self, ins: &Instruction) -> Option<(u8, u8)> {
        if ins.condition_code() == ConditionCode::None || ins.op_count() != 2 {
            if ins.rflags_modified() != 0 {
                self.0.clear();
            }
            return None;
        }
        let bit = |reg: Register| abi_bit(reg.full_register()).unwrap_or(0);
        let read = if ins.op1_kind() == OpKind::Register {
            bit(ins.op1_register())
        } else {
            bit(ins.memory_base()) | bit(ins.memory_index())
        };
        let to = ins.op0_register().full_register();
        let mut opposite = *ins;
        opposite.negate_condition_code();
        // A move of 16 bits leaves the rest in any case.
        let whole = ins.op0_register().size() >= 4;
        let both = whole && self.0.contains(&(to, opposite.condition_code()));
        if whole {
            self.0.push((to, ins.condition_code()));
        }
        Some((read, if both { bit(to) } else { 0 }))
    }
}

fn step_abi_rw(factory: &mut InstructionInfoFactory, ins: &Instruction, moves: &mut Moves, w: &mut u8, r: &mut u8) {
    if let Some((read, written)) = moves.step(ins) {
        *r |= read & !*w;
        *w |= written;
        return;
    }
    if let Some(bit) = sets_anew(ins).and_then(abi_bit) {
        *w |= bit;
        return;
    }
    let (mut ir, mut iw) = (0u8, 0u8);
    for u in factory.info(ins).used_registers() {
        if let Some(bit) = abi_bit(u.register().full_register()) {
            if matches!(u.access(), OpAccess::Read | OpAccess::CondRead | OpAccess::ReadWrite | OpAccess::ReadCondWrite)
            {
                ir |= bit;
            }
            if matches!(
                u.access(),
                OpAccess::Write | OpAccess::CondWrite | OpAccess::ReadWrite | OpAccess::ReadCondWrite
            ) {
                iw |= bit;
            }
        }
    }
    *r |= ir & !*w;
    *w |= iw;
}

struct Callee {
    mask: u8,
    stack: BTreeMap<usize, &'static str>,
    exact: bool,
    certain: u8,
    floats: Vec<FloatParam>,
    float_ret: Option<&'static str>,
}

fn import_floats(image: &Image, ct: u64) -> (Vec<FloatParam>, Option<&'static str>) {
    // 32-bit code has numbers on the stack, and the result in `st(0)`.
    let name = crate::runtime::plt_import(image, ct).filter(|_| crate::abi::ptr() == 8);
    name.and_then(xmm::import_float_sig).map_or_else(
        || (Vec::new(), None),
        |(n, ty)| ((0..n).map(|index| FloatParam { index, ty }).collect(), Some(ty)),
    )
}

fn callee_info(image: &Image, self_start: u64, ct: u64, depth: usize) -> Callee {
    if ct == self_start {
        return Callee {
            mask: 0,
            stack: BTreeMap::new(),
            exact: true,
            certain: 0,
            floats: Vec::new(),
            float_ret: None,
        };
    }
    let (floats, float_ret) = import_floats(image, ct);
    if let Some(arity) = crate::runtime::plt_import(image, ct).and_then(import_registers) {
        let mask = (1u8 << arity) - 1;
        return Callee { mask, stack: BTreeMap::new(), exact: true, certain: mask, floats, float_ret };
    }
    if let Some(tf) = image.function_at(ct).filter(|tf| tf.start == ct) {
        let sub = known_sig(image, &tf, depth + 1);
        let mask = sub.regs.into_iter().filter_map(abi_bit).fold(0u8, |a, b| a | b);
        if floats.is_empty() {
            let float_ret = sub.float_ret.filter(|r| !r.rax_written && !r.stored).map(|r| r.ty);
            return Callee {
                mask,
                stack: sub.stack.types.clone(),
                exact: sub.exact,
                certain: sub.certain,
                floats: sub.float_params,
                float_ret,
            };
        }
        let (stack, exact) = (sub.stack.types.clone(), sub.exact);
        return Callee { mask, stack, exact, certain: sub.certain, floats, float_ret };
    }
    Callee { mask: 0, stack: BTreeMap::new(), exact: false, certain: 0, floats, float_ret }
}

/// Float parameters and float return type of a direct call target, as its own signature shows them.
pub fn callee_float_abi(image: &Image, target: u64) -> (Vec<FloatParam>, Option<&'static str>) {
    let imported = import_floats(image, target);
    if !imported.0.is_empty() {
        return imported;
    }
    if let Some(f) = image.function_at(target).filter(|f| f.start == target) {
        let sig = fn_sig(image, &f);
        return (sig.float_params, sig.float_ret.filter(|r| !r.rax_written).map(|r| r.ty));
    }
    imported
}

pub fn fn_sig(image: &Image, function: &Range<u64>) -> FnSig {
    known_sig(image, function, 0)
}

/// The signatures that have been read, by the range of the function and how many callees deep the calls
/// that lead to it are: a callee is read less far.
pub type Cache = RwLock<HashMap<(u64, u64, usize), Arc<FnSig>>>;

fn known_sig(image: &Image, function: &Range<u64>, depth: usize) -> FnSig {
    let key = (function.start, function.end, depth);
    let cache = &image.metadata.signatures;
    if let Some(known) = cache.read().ok().and_then(|known| known.get(&key).cloned()) {
        return FnSig::clone(&known);
    }
    let sig = fn_sig_depth(image, function, depth);
    if let Ok(mut known) = cache.write() {
        known.insert(key, Arc::new(sig.clone()));
    }
    sig
}

/// The pushes that no call takes: `push ecx` makes room for a variable or for a number in floating point, or aligns the
/// stack, and says nothing of the register.
fn alignment(
    image: &Image,
    function: &Range<u64>,
    (code, prologue): (crate::stack_pointer::Code<'_>, &Prologue),
    depth: usize,
) -> std::collections::HashSet<u64> {
    let argument = |ins: &&Instruction| {
        ins.mnemonic() == Mnemonic::Push
            && ins.op0_kind() == OpKind::Register
            && abi_bit(ins.op0_register().full_register()).is_some()
            && !prologue.saves.contains(&ins.ip())
    };
    if crate::abi::shadow() > 0 || !code.insns.iter().any(|ins| argument(&ins)) {
        return std::collections::HashSet::new();
    }
    let track = Track::new(image, code, prologue);
    let known = |callee: &Range<u64>| {
        if depth >= 2 || *callee == *function {
            return None;
        }
        crate::i386::passed::taken_by(image, callee, &known_sig(image, callee, depth + 1))
    };
    let passed = crate::i386::passed::Passed::read(image, code, &track, &prologue.saves, &known);
    // `push ecx` can also give a local variable its value: the code loads it, and nothing else is stored there.
    let mut stores: std::collections::HashMap<i64, (bool, bool)> = std::collections::HashMap::new();
    for (at, ins) in code.insns.iter().enumerate() {
        let in_memory = (0..ins.op_count()).any(|operand| ins.op_kind(operand) == OpKind::Memory);
        if let Some(place) = track.place(at, ins).filter(|_| in_memory) {
            let writes = ins.op0_kind() == OpKind::Memory && !matches!(ins.mnemonic(), Mnemonic::Cmp | Mnemonic::Test);
            let known = stores.entry(place).or_default();
            *known = (known.0 || writes, known.1 || !writes);
        }
    }
    let local =
        |at: usize| track.at(at).is_some_and(|sp| stores.get(&(sp - crate::abi::ptr())) == Some(&(false, true)));
    let pushes = code.insns.iter().enumerate().filter(|(_, ins)| argument(ins));
    pushes.filter(|(at, ins)| !passed.passes(ins.ip()) && !local(*at)).map(|(_, ins)| ins.ip()).collect()
}

#[allow(clippy::too_many_lines)] // One CFG walk feeds both the integer and the SSE liveness.
fn fn_sig_depth(image: &Image, function: &Range<u64>, depth: usize) -> FnSig {
    let Some(bytes) = image.code(function) else {
        return FnSig {
            regs: Vec::new(),
            stack: Arc::default(),
            uses_fp: false,
            exact: false,
            certain: 0,
            float_params: Vec::new(),
            float_ret: None,
        };
    };
    let jt = tables_with_exits(image, function);
    let mut leaders = arms_within(&jt, function);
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
    crate::i386::pic::canonical(image, &mut insns, &jt);
    let prologue = Prologue::read(&insns);
    // A frame pointer set from rsp after the allocation reads as rsp (#338).
    crate::frame_alias::canonical(&mut insns);

    let starts: Vec<u64> = leaders.into_iter().collect();
    let idx_of = |addr: u64| starts.binary_search(&addr).ok();
    let n = starts.len();
    let code = crate::stack_pointer::Code { insns: &insns, starts: &starts, tables: &jt };
    let mut stack = StackArgs::read(image, code, function, &prologue);
    let mut factory = InstructionInfoFactory::new();
    let (mut gen_read, mut kill_write) = (vec![0u8; n], vec![0u8; n]);
    // The same for callees whose own calls are not all known: what they seem to take is a parameter of
    // this function only when no call has come before.
    let (mut gen_loose, mut kill_loose) = (vec![0u8; n], vec![0u8; n]);
    let calls_before = |b: usize, at: usize, insns: &[Instruction]| {
        let calls = |ins: &Instruction| matches!(ins.flow_control(), FlowControl::Call | FlowControl::IndirectCall);
        insns[code.block(b).start..at].iter().any(calls)
    };
    let mut xblocks = vec![xmm::XmmBlock::default(); n];
    let mut succs: Vec<Vec<usize>> = vec![Vec::new(); n];
    // (block, target, written ABI GPRs, written xmm0..7, the call)
    let mut calls: Vec<(usize, Option<u64>, u8, u8, usize)> = Vec::new();
    let (mut exact, mut has_tail) = (true, false);
    let aligns = alignment(image, function, (code, &prologue), depth);

    for b in 0..n {
        let (mut w, mut r, mut moves) = (0u8, 0u8, Moves::default());
        let xb = &mut xblocks[b];
        for at in code.block(b) {
            let ins = &insns[at];
            if !prologue.saves.contains(&ins.ip()) && !aligns.contains(&ins.ip()) {
                step_abi_rw(&mut factory, ins, &mut moves, &mut w, &mut r);
            }
            let comes_back = matches!(ins.flow_control(), FlowControl::Call | FlowControl::IndirectCall);
            // GCC keeps a value in a register that the callee leaves alone (#581).
            let changes = if comes_back { crate::xmm_live::call_clobbers(image, call_target(image, ins)) } else { 0 };
            xb.step(&mut factory, ins, crate::float_alu::masked_type(image, &insns, at), changes);
            match ins.flow_control() {
                FlowControl::Call | FlowControl::IndirectCall => {
                    calls.push((b, call_target(image, ins), w, xb.written, at));
                    w |= changed_args(image, call_target(image, ins));
                    xb.written |= changes.to_le_bytes()[0];
                }
                FlowControl::ConditionalBranch => {
                    if is_conditional_tail_call(ins, function) {
                        calls.push((b, call_target(image, ins), w, xb.written, at));
                    }
                    succs[b].extend(branch_target(ins).and_then(idx_of));
                    succs[b].extend((b + 1 < n).then_some(b + 1));
                }
                FlowControl::UnconditionalBranch | FlowControl::IndirectBranch => {
                    if let Some(tbl) = jt.iter().find(|t| t.jumps_at(ins.ip())) {
                        succs[b].extend(tbl.arms.iter().filter_map(|&arm| idx_of(arm)));
                    } else if is_call(ins, function) || ins.flow_control() == FlowControl::IndirectBranch {
                        calls.push((b, call_target(image, ins), w, xb.written, at));
                        has_tail = true;
                    } else {
                        succs[b].extend(branch_target(ins).and_then(idx_of));
                    }
                }
                _ => {}
            }
        }
        if b + 1 < n
            && code.block(b).last().map(|at| &insns[at]).is_some_and(|l| {
                matches!(l.flow_control(), FlowControl::Next | FlowControl::Call | FlowControl::IndirectCall)
            })
        {
            succs[b].push(b + 1);
        }
        (gen_read[b], kill_write[b]) = (r, w);
        kill_loose[b] = if calls_before(b, code.block(b).end, &insns) { ALL_ABI } else { w };
    }

    let mut call_rets: HashMap<u64, &'static str> = HashMap::new();
    let blocks: Vec<Range<usize>> = (0..n).map(|b| code.block(b)).collect();
    let imports = Imports::new(image, &insns);
    let unknown: Vec<usize> = calls.iter().map(|&(.., at)| at).filter(|&at| imports.is_unknown(&insns[at])).collect();
    // What the function reads for certain: its own instructions, and the calls that are known.
    let mut gen_certain = gen_read.clone();
    // A virtual method gets the parameters that this one hands on to it (#531).
    if depth < 2 {
        for (at, passed) in crate::pascal::handed_on::args(image, function, &insns, depth) {
            for &(b, _, w_mask, ..) in calls.iter().filter(|call| call.4 == at) {
                gen_certain[b] |= passed & !w_mask;
            }
        }
    }
    for (at, call) in crate::call_regs::at_calls(&insns, &blocks, &succs, &unknown) {
        for &(b, _, w_mask, ..) in calls.iter().filter(|call| call.4 == at) {
            gen_read[b] |= call.passed & !w_mask;
        }
    }
    for &(b, ct, w_mask, x_mask, at) in &calls {
        let ip = insns[at].ip();
        if let Some(ct) = ct {
            if depth < 2 {
                let callee = callee_info(image, function.start, ct, depth);
                let jumps = !matches!(insns[at].flow_control(), FlowControl::Call | FlowControl::IndirectCall);
                if !jumps {
                    stack.push_on(&insns[..at], &callee.stack);
                }
                if jumps && !callee.stack.is_empty() {
                    let track = Track::new(image, code, &prologue);
                    if track.balanced(image, code, function) {
                        stack.pass_on(b, &callee.stack);
                    }
                }
                if w_mask != ALL_ABI {
                    // Also behind another call (#559).
                    gen_certain[b] |= if callee.exact { callee.mask } else { callee.certain } & !w_mask;
                    if !callee.exact && !calls_before(b, at, &insns) {
                        gen_loose[b] |= callee.mask & !w_mask;
                    }
                    exact &= callee.exact;
                }
                let fmask = callee.floats.iter().fold(0u8, |m, p| m | (1 << p.index));
                let ty_of = |i: u8| callee.floats.iter().find(|p| p.index == i).map_or(xmm::F64, |p| p.ty);
                for param in &callee.floats {
                    xblocks[b].copies.takes(ip, param.index, param.ty);
                }
                xblocks[b].use_regs(fmask, x_mask, ip, true, |i| Some(ty_of(i)));
                if let Some(ty) = callee.float_ret {
                    call_rets.insert(ip, ty);
                }
            }
        } else if let Some(arity) = imports.name(&insns[at]).and_then(import_registers) {
            gen_certain[b] |= ((1u8 << arity) - 1) & !w_mask;
        } else if w_mask != ALL_ABI {
            exact = false;
        }
    }
    for (read, certain) in gen_read.iter_mut().zip(&gen_certain) {
        *read |= certain;
    }
    let certain = propagate_live_mask(&gen_certain, &kill_write, &succs);
    let loose = propagate_live_mask(&gen_loose, &kill_loose, &succs);
    let mut live_mask = propagate_live_mask(&gen_read, &kill_write, &succs) | loose;
    if let Some(max_k) = (0..6).rfind(|&k| (live_mask & (1 << k)) != 0).filter(|&k| k > 0) {
        let prefix_mask = (1u8 << max_k) - 1;
        for &(b, ct, w_mask, _, _) in &calls {
            if ct.is_none() {
                gen_read[b] |= prefix_mask & !w_mask;
            }
        }
        live_mask = propagate_live_mask(&gen_read, &kill_write, &succs) | loose;
    }
    let regs = ABI_ARGS.into_iter().filter(|&r| abi_bit(r).is_some_and(|b| (live_mask & b) != 0)).collect();

    let xgen: Vec<u8> = xblocks.iter().map(|x| x.read).collect();
    let xkill: Vec<u8> = xblocks.iter().map(|x| x.written).collect();
    let xexposed = exposed_reads(&xgen, &xkill, &succs, ALL_XMM);
    // An entry xmm value read only by bit moves or `*ps` operations is an integer SIMD lane
    // (`movq rax, xmm0` on an `__m128i`), not a float parameter, even next to unrelated float math.
    let xstrong: Vec<u8> = xblocks.iter().map(|x| x.strong).collect();
    let strong_exposed = exposed_reads(&xstrong, &xkill, &succs, ALL_XMM);
    let copy_uses = xmm::copy_uses(&xblocks, &succs);
    let evidence = xmm::float_evidence(&copy_uses, &strong_exposed);
    // A parameter that is only put aside on the stack is read there.
    let aside = (0..8u8).filter(|&i| copy_uses[usize::from(i)].is_some()).fold(0u8, |a, i| a | (1 << i));
    let live = xexposed.iter().fold(0u8, |a, e| a | e) & evidence | aside;
    let mut float_params = xmm::float_params(&xblocks, &xexposed, &copy_uses, live);
    let float_ret = float_ret::RetScan {
        insns: &insns,
        function,
        starts: &starts,
        succs: &succs,
        params: &float_params,
        call_ret: &|ip| call_rets.get(&ip).copied(),
        masked: &|at| crate::float_alu::masked_type(image, &insns, at),
        changes_rax: &|at| {
            let bit = crate::ssa_cfg::gpr_idx(Register::RAX).map_or(0, |bit| 1 << bit);
            crate::ssa_cfg::call_changes(image, call_target(image, &insns[at])) & bit != 0
        },
        has_tail,
    }
    .run();
    if let Some((ret, found)) = float_ret {
        let found = (0..8u8).filter(|index| found & 1 << index != 0);
        float_params.extend(found.map(|index| FloatParam { index, ty: ret.ty }));
        float_params.sort_by_key(|param| param.index);
    }
    let float_ret = float_ret.map(|(ret, _)| ret);
    let uses_fp = prologue.rbp_sp.is_some();
    FnSig { regs, stack: Arc::new(stack), uses_fp, exact, certain, float_params, float_ret }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod xmm_tests;
