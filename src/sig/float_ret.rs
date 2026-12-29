/*
 * xref — Ultra blazing fast cross-references of an x86-64 ELF binary
 * Copyright (c) 2026 Alexander Panasenko
 *
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Scalar floating-point return detection: a forward dataflow over the CFG that tracks what last
//! wrote each of `xmm0`..`xmm15` (and whether `rax` holds a non-call write) up to every `ret`.

use std::collections::BTreeSet;
use std::ops::Range;

use iced_x86::{FlowControl, Instruction, InstructionInfoFactory, Mnemonic, OpAccess, OpKind, Register};

use super::xmm::{F32, F64, FloatParam, FloatRet, is_reg_copy, reg_operand, result_width, xmm_rw, xmm_zero_idiom};
use crate::scan::branch_target;
use crate::sig::sets_anew;

/// Not written since the entry.
const ENTRY: u32 = 1;
const K_F64: u32 = 2;
const K_F32: u32 = 4;
/// `xorps x, x`: zero of either width.
const ZERO: u32 = 8;
/// Written by a non-floating instruction or clobbered by a call.
const OTHER: u32 = 16;
/// Something has read it since it was written.
const READ: u32 = 32;
/// A store to memory outside of the frame has taken it.
const STORED: u32 = 64;

/// The value that `xmm{index}` had at the entry, and nothing has read.
const fn entry(index: u8) -> u32 {
    ENTRY | 1 << (index + 8)
}

fn width_bit(ty: &str) -> u32 {
    if ty == F32 { K_F32 } else { K_F64 }
}

#[derive(Clone, PartialEq, Eq)]
struct RetState {
    kinds: [u32; 16],
    /// The instructions that may have left the value in `rax`; none for what nothing has written, a call has
    /// left or the function has read again.
    rax: BTreeSet<usize>,
    /// The function itself has written what `rax` holds, whether something has read it or not.
    held: bool,
}

impl RetState {
    fn merged(&self, other: &Self) -> Self {
        let mut m = self.clone();
        for (k, v) in m.kinds.iter_mut().zip(other.kinds) {
            *k |= v;
        }
        m.rax.extend(&other.rax);
        m.held &= other.held;
        m
    }
}

pub struct RetScan<'a> {
    pub insns: &'a [Instruction],
    pub function: &'a Range<u64>,
    pub starts: &'a [u64],
    pub succs: &'a [Vec<usize>],
    pub params: &'a [FloatParam],
    /// Float type returned by the direct callee of a call at this ip.
    pub call_ret: &'a dyn Fn(u64) -> Option<&'static str>,
    /// The type of the value whose sign the instruction at this index flips or clears with a mask.
    pub masked: &'a dyn Fn(usize) -> Option<&'static str>,
    /// Whether the call at this index can change `rax`.
    pub changes_rax: &'a dyn Fn(usize) -> bool,
    /// Some path leaves the function by a tail call (`jmp` to another function, indirect `jmp`).
    pub has_tail: bool,
}

/// A non-call write of `rax`; `pop rax` (the epilogue of a `push rax` stack alignment) restores
/// rather than produces a value.
fn writes_rax(factory: &mut InstructionInfoFactory, ins: &Instruction) -> bool {
    if ins.mnemonic() == Mnemonic::Pop {
        return false;
    }
    sets_anew(ins) == Some(Register::RAX)
        || factory.info(ins).used_registers().iter().any(|u| {
            u.register().full_register() == Register::RAX
                && matches!(
                    u.access(),
                    OpAccess::Write | OpAccess::CondWrite | OpAccess::ReadWrite | OpAccess::ReadCondWrite
                )
        })
}

/// A read of `rax`, as an operand or in an address; a zero idiom (`xor eax, eax`) reads nothing.
fn reads_rax(factory: &mut InstructionInfoFactory, ins: &Instruction) -> bool {
    sets_anew(ins) != Some(Register::RAX)
        && factory.info(ins).used_registers().iter().any(|u| {
            u.register().full_register() == Register::RAX
                && matches!(
                    u.access(),
                    OpAccess::Read | OpAccess::CondRead | OpAccess::ReadWrite | OpAccess::ReadCondWrite
                )
        })
}

fn compares(ins: &Instruction) -> bool {
    use Mnemonic as M;
    matches!(ins.mnemonic(), M::Cmpsd | M::Cmpss | M::Cmppd | M::Cmpps | M::Vcmpsd | M::Vcmpss | M::Vcmppd | M::Vcmpps)
}

/// Whether `ins` uses `rax` for an address or a number in floating point, or sets a part of it only: what
/// `rax` had before is no result, also on a way around `ins`.
fn takes_rax_apart(ins: &Instruction) -> bool {
    let is = |register: Register| register.full_register() == Register::RAX;
    let part = ins.op0_kind() == OpKind::Register && is(ins.op0_register()) && ins.op0_register().size() < 4;
    let converts = ins.op0_kind() == OpKind::Register
        && ins.op0_register().is_xmm()
        && (1..ins.op_count()).any(|operand| ins.op_kind(operand) == OpKind::Register && is(ins.op_register(operand)));
    part || converts || is(ins.memory_base()) || is(ins.memory_index())
}

impl RetScan<'_> {
    /// `scratch` gets the instructions whose value in `rax` is no result.
    fn transfer(
        &self,
        factory: &mut InstructionInfoFactory,
        st: &mut RetState,
        at: usize,
        scratch: &mut BTreeSet<usize>,
    ) {
        let ins = &self.insns[at];
        if matches!(ins.flow_control(), FlowControl::Call | FlowControl::IndirectCall) {
            st.kinds = [OTHER; 16];
            st.kinds[0] = (self.call_ret)(ins.ip()).map_or(OTHER, width_bit);
            // GCC keeps the result in `eax` over a call of a function in the same file that does not use it.
            if (self.changes_rax)(at) {
                st.rax.clear();
                st.held = false;
            }
            return;
        }
        // A value read after it was written is a scratch one (`lea rax, [mask]; andpd xmm0, [rax]`),
        // not a result left for the caller.
        if takes_rax_apart(ins) {
            scratch.extend(&st.rax);
        }
        // `dec eax; jne` counts, and `xor eax, 5; jg` tests.
        if ins.flow_control() == FlowControl::ConditionalBranch
            && let Some(sets) = self.insns[..at].iter().rposition(|before| before.rflags_modified() != 0)
            && st.rax.contains(&sets)
        {
            scratch.insert(sets);
        }
        if reads_rax(factory, ins) {
            st.rax.clear();
        }
        if writes_rax(factory, ins) {
            st.rax = BTreeSet::from([at]);
            st.held = true;
        }
        if let Some(d) = xmm_zero_idiom(ins) {
            st.kinds[usize::from(d)] = ZERO;
            return;
        }
        let (r, w) = xmm_rw(factory, ins);
        let dest = reg_operand(ins, 0);
        let stores = ins.op0_kind() == OpKind::Memory
            && !matches!(ins.memory_base().full_register(), Register::RSP | Register::RBP);
        for i in (0..16u8).filter(|i| r & (1 << i) != 0) {
            st.kinds[usize::from(i)] |= if stores { READ | STORED } else { READ };
        }
        for i in (0..16u8).filter(|i| w & (1 << i) != 0) {
            st.kinds[usize::from(i)] = if dest != Some(i) {
                OTHER
            } else if is_reg_copy(ins) {
                reg_operand(ins, 1).map_or(OTHER, |s| st.kinds[usize::from(s)] & !READ)
            } else if compares(ins) {
                // All bits set or none: the mask of a choice, and no number.
                OTHER
            } else {
                (self.masked)(at).or_else(|| result_width(ins.mnemonic())).map_or(OTHER, width_bit)
            };
        }
    }

    /// The type of the result when every `ret` has a value of `kinds` in `xmm0`, and the registers whose values at
    /// the entry it can be though nothing else says that they are parameters.
    fn result(&self, kinds: u32) -> Option<(&'static str, u8)> {
        let (mut widths, mut found) = (kinds & (K_F64 | K_F32), 0);
        // An untouched `xmm0` returns the parameter it holds, when another path writes a result.
        let mut wrote = widths != 0;
        for index in (0..16u8).filter(|&index| kinds & entry(index) & !ENTRY != 0) {
            match self.params.iter().find(|param| param.index == index) {
                Some(param) => {
                    widths |= width_bit(param.ty);
                    wrote |= index > 0;
                }
                // `movaps xmm0, xmm1; ret` behind a branch, and a number on the other way.
                None if (1..8).contains(&index) => found |= 1 << index,
                None => return None,
            }
        }
        let ty = match widths {
            K_F64 => F64,
            K_F32 => F32,
            _ => return None,
        };
        (wrote && kinds & OTHER == 0).then_some((ty, found))
    }

    /// Scalar float type in `xmm0` at every reachable `ret`, or `None` when some path leaves it
    /// unwritten (unless it is a float parameter and another path writes a float result: `x < y ? x :
    /// y * 2`), writes it with a non-floating instruction, or leaves the function by a tail call. The registers
    /// behind it, as bits, hold parameters of the same type that only the `ret` shows.
    pub fn run(&self) -> Option<(FloatRet, u8)> {
        let n = self.starts.len();
        if self.has_tail || n == 0 {
            return None;
        }
        let idx_range = |b: usize| {
            let lo = self.insns.partition_point(|i| i.ip() < self.starts[b]);
            let end = self.starts.get(b + 1).copied().unwrap_or(self.function.end);
            lo..self.insns.partition_point(|i| i.ip() < end)
        };
        let mut factory = InstructionInfoFactory::new();
        let mut in_state: Vec<Option<RetState>> = vec![None; n];
        in_state[0] = Some(RetState {
            kinds: std::array::from_fn(|at| entry(u8::try_from(at).unwrap_or(0))),
            rax: BTreeSet::new(),
            held: false,
        });
        let (mut work, mut ret_kinds, mut any_ret) = (vec![0usize], 0u32, false);
        let (mut left, mut scratch, mut rax_held) = (BTreeSet::new(), BTreeSet::new(), true);
        while let Some(b) = work.pop() {
            let Some(mut st) = in_state[b].clone() else { continue };
            for at in idx_range(b) {
                let ins = &self.insns[at];
                match ins.flow_control() {
                    FlowControl::Return => {
                        (ret_kinds, any_ret) = (ret_kinds | st.kinds[0], true);
                        left.extend(&st.rax);
                        rax_held &= st.held;
                    }
                    FlowControl::ConditionalBranch | FlowControl::UnconditionalBranch
                        if branch_target(ins).is_some_and(|t| !self.function.contains(&t)) =>
                    {
                        return None;
                    }
                    _ => self.transfer(&mut factory, &mut st, at, &mut scratch),
                }
            }
            for &s in &self.succs[b] {
                let merged = in_state[s].as_ref().map_or_else(|| st.clone(), |old| old.merged(&st));
                if in_state[s].as_ref() != Some(&merged) {
                    in_state[s] = Some(merged);
                    work.push(s);
                }
            }
        }
        // `xorps xmm0, xmm0; ret` returns 0.0 when nothing has read the zero.
        if any_ret && ret_kinds == ZERO && left.is_empty() {
            return Some((FloatRet { ty: F64, rax_written: false, stored: false, rax_held }, 0));
        }
        let (ty, found) = self.result(ret_kinds).filter(|_| any_ret)?;
        let rax_written = !left.is_subset(&scratch);
        Some((FloatRet { ty, rax_written, stored: ret_kinds & STORED != 0, rax_held }, found))
    }
}
