/*
 * XRef — Register state of the `run` interpreter
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Sixteen general registers, `rip`, `rflags` and sixteen 128-bit `xmm` registers, with the
//! x86-64 rules for partial writes: a 32-bit write zero-extends, 8- and 16-bit writes merge.

use iced_x86::{ConditionCode, Register};

use super::alu::{CF, OF, PF, SF, ZF, mask};
use super::stop::Fault;

pub const RAX: usize = 0;
pub const RCX: usize = 1;
pub const RDX: usize = 2;
pub const RBP: usize = 5;
pub const RSP: usize = 4;
pub const RSI: usize = 6;
pub const RDI: usize = 7;

/// `rflags` at entry: the always-one bit 1 and the interrupt flag.
const INITIAL_FLAGS: u64 = 0x202;

#[derive(Clone, Debug)]
pub struct Machine {
    pub gpr: [u64; 16],
    pub rip: u64,
    pub flags: u64,
    pub xmm: [u128; 16],
}

impl Default for Machine {
    fn default() -> Self {
        Self { gpr: [0; 16], rip: 0, flags: INITIAL_FLAGS, xmm: [0; 16] }
    }
}

/// `(index, shift, bits)` of a general register: `ah`..`bh` are bits 8..16 of their register.
fn slot(register: Register) -> Result<(usize, u32, u32), Fault> {
    if !register.is_gpr() {
        return Err(Fault::unsupported(format!("register {register:?}")));
    }
    let index = register.full_register() as usize - Register::RAX as usize;
    let size = u32::try_from(register.size()).unwrap_or(0) * 8;
    let shift = if matches!(register, Register::AH | Register::CH | Register::DH | Register::BH) { 8 } else { 0 };
    Ok((index, shift, size))
}

pub fn xmm_index(register: Register) -> Result<usize, Fault> {
    if register.is_xmm() {
        let index = register as usize - Register::XMM0 as usize;
        if index < 16 {
            return Ok(index);
        }
    }
    Err(Fault::unsupported(format!("register {register:?}")))
}

impl Machine {
    pub fn get(&self, register: Register) -> Result<u64, Fault> {
        let (index, shift, bits) = slot(register)?;
        Ok((self.gpr[index] >> shift) & mask(bits))
    }

    pub fn set(&mut self, register: Register, value: u64) -> Result<(), Fault> {
        let (index, shift, bits) = slot(register)?;
        let full = &mut self.gpr[index];
        *full = match bits {
            64 => value,
            32 => value & mask(32),
            _ => (*full & !(mask(bits) << shift)) | ((value & mask(bits)) << shift),
        };
        Ok(())
    }

    pub fn xmm(&self, register: Register) -> Result<u128, Fault> {
        Ok(self.xmm[xmm_index(register)?])
    }

    pub fn set_xmm(&mut self, register: Register, value: u128) -> Result<(), Fault> {
        self.xmm[xmm_index(register)?] = value;
        Ok(())
    }

    pub const fn flag(&self, bit: u64) -> bool {
        self.flags & bit != 0
    }

    /// Replace the flags in `affected` with those of `computed`.
    pub const fn update_flags(&mut self, affected: u64, computed: u64) {
        self.flags = (self.flags & !affected) | (computed & affected);
    }

    pub const fn condition(&self, code: ConditionCode) -> bool {
        let less = self.flag(SF) != self.flag(OF);
        match code {
            ConditionCode::o => self.flag(OF),
            ConditionCode::no => !self.flag(OF),
            ConditionCode::b => self.flag(CF),
            ConditionCode::ae => !self.flag(CF),
            ConditionCode::e => self.flag(ZF),
            ConditionCode::ne => !self.flag(ZF),
            ConditionCode::be => self.flag(CF) || self.flag(ZF),
            ConditionCode::a => !self.flag(CF) && !self.flag(ZF),
            ConditionCode::s => self.flag(SF),
            ConditionCode::ns => !self.flag(SF),
            ConditionCode::p => self.flag(PF),
            ConditionCode::np => !self.flag(PF),
            ConditionCode::l => less,
            ConditionCode::ge => !less,
            ConditionCode::le => self.flag(ZF) || less,
            ConditionCode::g => !self.flag(ZF) && !less,
            ConditionCode::None => true,
        }
    }
}
