/*
 * XRef — where rsp stands at each instruction of a function (#497)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! `rsp` at each instruction of a function, counted from its value at the entry, and the places on the
//! stack that the instructions name through it or through a frame pointer.

use std::ops::Range;

use iced_x86::{FlowControl, Instruction, Mnemonic, OpKind, Register};

use crate::image::Image;
use crate::prologue::{Prologue, moved};
use crate::scan::branch_target;
use crate::tables::Table;

/// The instructions of a function and the starts of its blocks, both in order.
#[derive(Clone, Copy)]
pub struct Code<'a> {
    pub insns: &'a [Instruction],
    pub starts: &'a [u64],
    pub tables: &'a [Table],
}

impl Code<'_> {
    /// The instructions of the block `block`, as a range of `insns`.
    pub fn block(&self, block: usize) -> Range<usize> {
        let at = |address: u64| self.insns.partition_point(|ins| ins.ip() < address);
        at(self.starts[block])..self.starts.get(block + 1).map_or(self.insns.len(), |&next| at(next))
    }

    /// The blocks that can run after the block `block`.
    pub fn successors(&self, block: usize) -> Vec<usize> {
        let block_at = |address: u64| self.starts.binary_search(&address).ok();
        let Some(last) = self.block(block).last().map(|index| &self.insns[index]) else { return Vec::new() };
        let target = branch_target(last).and_then(block_at);
        let behind = (block + 1 < self.starts.len()).then_some(block + 1);
        match last.flow_control() {
            FlowControl::UnconditionalBranch | FlowControl::IndirectBranch => {
                let table = self.tables.iter().find(|table| table.jumps_at(last.ip()));
                let arms = table.map(|table| table.arms.iter().filter_map(|&arm| block_at(arm)).collect());
                arms.unwrap_or_else(|| target.into_iter().collect())
            }
            FlowControl::Return | FlowControl::Interrupt | FlowControl::Exception => Vec::new(),
            FlowControl::ConditionalBranch => target.into_iter().chain(behind).collect(),
            _ => behind.into_iter().collect(),
        }
    }
}

/// `rsp` at the instructions of a function.
#[derive(Debug, Default)]
pub struct Track {
    /// Before each instruction, from the value at the entry; none where the ways do not agree.
    at: Vec<Option<i64>>,
    /// `rsp` after the prologue and at `mov rbp, rsp`.
    frame_sp: i64,
    rbp_sp: Option<i64>,
    /// Whether each move of `rsp` is by a known amount and the ways agree.
    pub exact: bool,
}

/// The displacement of the memory operand of `ins`: a 32-bit one is not sign-extended in the decoder.
pub fn displacement(ins: &Instruction) -> i64 {
    if crate::abi::ptr() == 4 {
        i64::from(ins.memory_displacement32().cast_signed())
    } else {
        ins.memory_displacement64().cast_signed()
    }
}

/// `rsp` after `ins`, and whether the move is by a known amount.
pub fn step(image: &Image, ins: &Instruction, sp: Option<i64>, rbp_sp: Option<i64>) -> (Option<i64>, bool) {
    let ptr = crate::abi::ptr();
    let dst = (ins.op0_kind() == OpKind::Register).then(|| ins.op0_register().full_register());
    match ins.mnemonic() {
        Mnemonic::Push => (sp.map(|sp| sp - ptr), true),
        Mnemonic::Pop if dst == Some(Register::RSP) => (None, false),
        Mnemonic::Pop => (sp.map(|sp| sp + ptr), true),
        Mnemonic::Mov
            if rbp_sp.is_some()
                && dst == Some(Register::RSP)
                && ins.op1_register().full_register() == Register::RBP =>
        {
            (rbp_sp, true)
        }
        Mnemonic::Lea
            if dst == Some(Register::RSP)
                && ins.memory_base().full_register() == Register::RBP
                && ins.memory_index() == Register::None
                && rbp_sp.is_some() =>
        {
            (rbp_sp.map(|sp| sp + displacement(ins)), true)
        }
        Mnemonic::Leave => (rbp_sp.map(|sp| sp + ptr), rbp_sp.is_some()),
        // A 32-bit callee can take its stack arguments away with `ret N`.
        Mnemonic::Call if ptr == 4 => {
            let callee = crate::graph::call_target(image, ins).and_then(|at| image.function_at(at));
            let pops = callee.map_or(0, |callee| crate::i386::conv::callee_pops(image, &callee));
            (sp.map(|sp| sp + pops.cast_signed()), true)
        }
        _ if dst == Some(Register::RSP) => moved(ins).map_or((None, false), |by| (sp.map(|sp| sp + by), true)),
        _ => (sp, true),
    }
}

impl Track {
    pub fn new(image: &Image, code: Code<'_>, prologue: &Prologue) -> Self {
        let Prologue { frame_sp, rbp_sp, .. } = *prologue;
        let mut track = Self { at: vec![None; code.insns.len()], frame_sp, rbp_sp, exact: true };
        let blocks = code.starts.len();
        if blocks == 0 {
            return track;
        }
        let (mut entry, mut visited, mut queue) = (vec![None; blocks], vec![false; blocks], vec![0]);
        (entry[0], visited[0]) = (Some(0), true);
        while let Some(block) = queue.pop() {
            let mut sp = entry[block];
            for index in code.block(block) {
                let ins = &code.insns[index];
                track.at[index] = sp;
                let (next, known) = step(image, ins, sp, rbp_sp);
                (sp, track.exact) = (next, track.exact && known);
            }
            for block in code.successors(block) {
                if !visited[block] {
                    (visited[block], entry[block]) = (true, sp);
                    queue.push(block);
                } else if entry[block] != sp && entry[block].is_some() {
                    (entry[block], track.exact) = (None, false);
                    queue.push(block);
                }
            }
        }
        track
    }

    /// `rsp` before the instruction `index`, from its value at the entry.
    pub fn at(&self, index: usize) -> Option<i64> {
        self.at.get(index).copied().flatten()
    }

    /// `rsp` at `mov rbp, rsp`.
    pub const fn frame(&self) -> Option<i64> {
        self.rbp_sp
    }

    /// [`Track::at`], and where it is not known, in code that only an exception reaches, `rsp` as the
    /// prologue leaves it.
    pub fn assumed(&self, index: usize) -> i64 {
        self.at(index).unwrap_or(self.frame_sp)
    }

    /// The place on the stack that the memory operand of the instruction `index` names, without what an
    /// index register adds: its distance from `rsp` at the entry.
    pub fn place(&self, index: usize, ins: &Instruction) -> Option<i64> {
        if ins.is_ip_rel_memory_operand() || ins.segment_prefix() != Register::None {
            return None;
        }
        let base = match ins.memory_base().full_register() {
            Register::RSP => match self.rbp_sp {
                Some(_) => self.at(index)?,
                None => self.assumed(index),
            },
            Register::RBP => self.rbp_sp?,
            _ => return None,
        };
        Some(base + displacement(ins))
    }

    /// Whether the function leaves with `rsp` as it was at its entry. A part of a function that stands
    /// away from it, and is entered with a jump, does not.
    pub fn balanced(&self, image: &Image, code: Code<'_>, function: &Range<u64>) -> bool {
        let mut left = false;
        for (index, ins) in code.insns.iter().enumerate() {
            let leaves = match ins.flow_control() {
                FlowControl::Return => true,
                FlowControl::IndirectBranch => !code.tables.iter().any(|table| table.jumps_at(ins.ip())),
                FlowControl::UnconditionalBranch => crate::listing::is_call(ins, function),
                _ => false,
            };
            if !leaves {
                continue;
            }
            let Some(sp) = self.at(index) else {
                // Not reached, or reached with `rsp` at a place that is not known.
                if !self.exact {
                    return false;
                }
                continue;
            };
            let into = branch_target(ins).and_then(|to| Some((to, image.function_at(to)?)));
            if sp != 0 || into.is_some_and(|(to, other)| other.start != to) {
                return false;
            }
            left = true;
        }
        left
    }
}
