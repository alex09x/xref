/*
 * XRef — Operand access of the `run` interpreter
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! One case in progress: registers, memory, call frames and the stubs and panic locations calls
//! are checked against, with reads and writes of instruction operands.

use std::collections::HashMap;

use iced_x86::{Instruction, OpKind, Register};

use super::case::{StubKey, StubRet};
use super::machine::{Machine, RSP};
use super::mapping::Mapping;
use super::memory::Memory;
use super::stop::{Fault, Frame};

pub struct Cpu<'m, 'a> {
    pub m: Machine,
    pub mem: Memory<'m, 'a>,
    pub map: &'m Mapping<'a>,
    /// Innermost last.
    pub frames: Vec<Frame>,
    pub stubs: &'m [(StubKey, StubRet)],
    /// Panic `Location` places and their `file:line:col`.
    pub locations: &'m HashMap<u64, String>,
    pub steps: u64,
    pub max_steps: u64,
}

/// Width in bits of operand `i` of a register or memory (an immediate takes operand 0's width).
pub fn width(ins: &Instruction, i: u32) -> u32 {
    let bytes = |i: u32| match ins.op_kind(i) {
        OpKind::Register => ins.op_register(i).size(),
        OpKind::Memory => ins.memory_size().size(),
        _ => 0,
    };
    let size = match bytes(i) {
        0 if i > 0 => bytes(0),
        0 => 1,
        size => size,
    };
    u32::try_from(size).unwrap_or(0) * 8
}

/// A memory operand that is a displacement alone (an absolute SIB form or `moffs`) addressed with
/// 32 bits by the `0x67` prefix. It has no register whose width tells, and iced gives such a
/// displacement 4 bytes where 64-bit addressing gives it 8.
pub fn absolute_32(ins: &Instruction) -> bool {
    let absolute = ins.memory_base() == Register::None && ins.memory_index() == Register::None;
    absolute && ins.memory_displ_size() < 8
}

/// What an instruction does to `rip`.
#[derive(Debug, PartialEq, Eq)]
pub enum Flow {
    Next,
    Jump(u64),
    /// The entry function returned.
    Done,
}

impl<'m, 'a> Cpu<'m, 'a> {
    pub fn new(map: &'m Mapping<'a>, stubs: &'m [(StubKey, StubRet)], locations: &'m HashMap<u64, String>) -> Self {
        Self {
            m: Machine::default(),
            mem: Memory::new(map),
            map,
            frames: Vec::new(),
            stubs,
            locations,
            steps: 0,
            max_steps: u64::MAX,
        }
    }

    /// The effective address of the memory operand (`fs`/`gs` and 32-bit addressing are stops).
    pub fn address(&self, ins: &Instruction) -> Result<u64, Fault> {
        if matches!(ins.memory_segment(), Register::FS | Register::GS) {
            return Err(Fault::unsupported("fs/gs segment"));
        }
        if ins.memory_base() == Register::EIP || absolute_32(ins) {
            return Err(Fault::unsupported("32-bit addressing"));
        }
        if ins.is_ip_rel_memory_operand() {
            return Ok(ins.ip_rel_memory_address());
        }
        let register = |register: Register| -> Result<u64, Fault> {
            match register {
                Register::None => Ok(0),
                _ if register.size() == 8 => self.m.get(register),
                _ => Err(Fault::unsupported("32-bit addressing")),
            }
        };
        let base = register(ins.memory_base())?;
        let index = register(ins.memory_index())?;
        let scaled = index.wrapping_mul(u64::from(ins.memory_index_scale()));
        Ok(base.wrapping_add(scaled).wrapping_add(ins.memory_displacement64()))
    }

    /// Operand `i` read as `bits` (registers and memory) or as its sign-extended immediate.
    pub fn read(&self, ins: &Instruction, i: u32) -> Result<u64, Fault> {
        match ins.op_kind(i) {
            OpKind::Register => self.m.get(ins.op_register(i)),
            OpKind::Memory => self.mem.read(self.address(ins)?, width(ins, i)),
            OpKind::Immediate8
            | OpKind::Immediate16
            | OpKind::Immediate32
            | OpKind::Immediate64
            | OpKind::Immediate8to16
            | OpKind::Immediate8to32
            | OpKind::Immediate8to64
            | OpKind::Immediate32to64 => Ok(ins.immediate(i)),
            kind => Err(Fault::unsupported(format!("operand {kind:?}"))),
        }
    }

    pub fn write(&mut self, ins: &Instruction, i: u32, value: u64) -> Result<(), Fault> {
        match ins.op_kind(i) {
            OpKind::Register => self.m.set(ins.op_register(i), value),
            OpKind::Memory => {
                let bits = width(ins, i);
                self.mem.write(self.address(ins)?, bits, value)
            }
            kind => Err(Fault::unsupported(format!("operand {kind:?}"))),
        }
    }

    /// Fault as a write of operand `i` would, without writing it: a read-modify-write instruction
    /// that leaves its memory operand as it was still needs write access to it.
    pub fn check_writable(&self, ins: &Instruction, i: u32) -> Result<(), Fault> {
        if ins.op_kind(i) != OpKind::Memory {
            return Ok(());
        }
        let bytes = usize::try_from(width(ins, i) / 8).unwrap_or(0);
        self.mem.check_writable(self.address(ins)?, bytes)
    }

    pub fn push(&mut self, value: u64) -> Result<(), Fault> {
        let rsp = self.m.gpr[RSP].wrapping_sub(8);
        self.mem.write(rsp, 64, value)?;
        self.m.gpr[RSP] = rsp;
        Ok(())
    }

    pub fn pop(&mut self) -> Result<u64, Fault> {
        let rsp = self.m.gpr[RSP];
        let value = self.mem.read(rsp, 64)?;
        self.m.gpr[RSP] = rsp.wrapping_add(8);
        Ok(value)
    }
}
