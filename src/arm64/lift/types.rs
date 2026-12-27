/*
 * XRef — AArch64 pseudo-C: the types of registers and stack slots from their uses (#373)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! The declarations `c` prints take their types from how the instructions use each register and
//! stack slot: a `w` register is 32 bits wide and an `x` register 64, a register used as the base
//! of an address is a pointer, one compared with a signed condition is signed, a `d` register is
//! an `f64`. A stack slot is as wide as the widest load or store reaching it.

use std::collections::BTreeMap;

use yaxpeax_arm::armv8::a64::{Opcode, Operand, SIMDSizeCode, SizeCode};

use super::Function;
use super::access::is_pair_load;
use super::insn::{memory_type, width};
use crate::c_types::Declared;

/// How the instructions use one register.
#[derive(Clone, Copy, Default)]
#[allow(clippy::struct_excessive_bools)] // Independent observations, merged by `|`.
pub struct Use {
    narrow: bool,
    wide: bool,
    pointer: bool,
    signed: bool,
    single: bool,
    double: bool,
    vector: bool,
}

/// A stack slot: its widest access and whether a SIMD register moves it.
#[derive(Clone, Copy, Default)]
pub struct Slot {
    pub width: i64,
    pub float: bool,
}

/// What the instructions say about every register (0 to 30, SIMD 32 to 63) and stack slot (by
/// offset from the stack pointer at entry).
pub struct Facts {
    regs: [Use; 64],
    /// The uses before each register is first written: the parameters'.
    params: [Use; 64],
    /// The registers that hold more than 32 bits somewhere: a parameter, the result of a call, or what an
    /// `x` register gets. A write to `w1` clears the upper half of `x1`.
    whole: u64,
    /// The widths the instructions writing `x0` give it.
    returned: Use,
    pub slots: BTreeMap<i64, Slot>,
}

/// Record the width of a register operand.
fn note(regs: &mut [Use; 64], operand: &Operand) {
    match *operand {
        Operand::Register(size, n) | Operand::RegisterOrSP(size, n) | Operand::RegShift(_, _, size, n) if n < 31 => {
            let entry = &mut regs[usize::from(n)];
            if size == SizeCode::W { entry.narrow = true } else { entry.wide = true }
        }
        Operand::SIMDRegister(size, n) => {
            let entry = &mut regs[32 + usize::from(n & 31)];
            match size {
                SIMDSizeCode::S => entry.single = true,
                SIMDSizeCode::D => entry.double = true,
                _ => entry.vector = true,
            }
        }
        Operand::SIMDRegisterElements(_, n, _) => regs[32 + usize::from(n & 31)].vector = true,
        _ => {}
    }
}

impl Use {
    /// Add what another use says; widths and pointer use only with `widths`.
    const fn merge(&mut self, other: Self, widths: bool) {
        self.signed |= other.signed;
        if widths {
            self.narrow |= other.narrow;
            self.wide |= other.wide;
            self.pointer |= other.pointer;
            self.single |= other.single;
            self.double |= other.double;
            self.vector |= other.vector;
        }
    }
}

/// The C type of a register used as `entry` says.
const fn ty_of(entry: Use, register: usize) -> &'static str {
    if register >= 32 {
        return if entry.vector {
            "u128"
        } else if entry.single && !entry.double {
            "f32"
        } else {
            "f64"
        };
    }
    match (entry.pointer, entry.narrow && !entry.wide, entry.signed) {
        (true, _, _) => "const void *",
        (false, true, true) => "i32",
        (false, true, false) => "u32",
        (false, false, true) => "i64",
        (false, false, false) => "u64",
    }
}

/// The register as the instructions name it: `w1` when only its low half is used, `d0`.
fn name_of(entry: Use, register: usize) -> String {
    match register {
        32.. if entry.single && !entry.double => format!("s{}", register - 32),
        32.. => format!("d{}", register - 32),
        _ if entry.narrow && !entry.wide => format!("w{register}"),
        _ => format!("x{register}"),
    }
}

/// The register an operand names (SIMD 32 and up).
fn operand_register(operand: &Operand) -> Option<usize> {
    match *operand {
        Operand::SIMDRegister(_, n) | Operand::SIMDRegisterElements(_, n, _) => Some(32 + usize::from(n & 31)),
        _ => compared(operand),
    }
}

/// The general registers an operand reads, for a comparison.
fn compared(operand: &Operand) -> Option<usize> {
    match *operand {
        Operand::Register(_, n) | Operand::RegisterOrSP(_, n) | Operand::RegShift(_, _, _, n) if n < 31 => {
            Some(usize::from(n))
        }
        _ => None,
    }
}

impl Facts {
    pub fn of(function: &Function) -> Self {
        let mut regs = [Use::default(); 64];
        let mut params = [Use::default(); 64];
        let mut written: u64 = 0;
        let mut whole = function.live_in.first().copied().unwrap_or(0);
        let mut returned = Use::default();
        let mut slots: BTreeMap<i64, Slot> = BTreeMap::new();
        let mut last_compare: Vec<usize> = Vec::new();
        for (index, line) in function.lines.iter().enumerate() {
            let Some(instruction) = &line.instruction else { continue };
            let ops = &instruction.operands;
            let opcode = instruction.opcode;
            let mut here = [Use::default(); 64];
            for operand in ops {
                note(&mut here, operand);
            }
            let memory = ops.iter().find_map(|operand| match *operand {
                Operand::RegPreIndex(base, offset, _) => Some((base, i64::from(offset))),
                Operand::RegPostIndex(base, _)
                | Operand::RegRegOffset(base, ..)
                | Operand::RegPostIndexReg(base, _) => Some((base, 0)),
                _ => None,
            });
            if let Some((base, offset)) = memory {
                let (sp, fp) = function.frame[index];
                let frame = match base {
                    31 => sp,
                    29 => fp,
                    _ => None,
                };
                if let Some(frame) = frame {
                    if !function.bookkeeping[index] {
                        let size = width(memory_type(opcode, &ops[0]));
                        let float = matches!(ops[0], Operand::SIMDRegister(..));
                        let pair = matches!(opcode, Opcode::STP | Opcode::STNP) || is_pair_load(opcode);
                        let count = if pair { 2 } else { 1 };
                        for at in (0..count).map(|k| frame + offset + k * size) {
                            let slot = slots.entry(at).or_default();
                            slot.width = slot.width.max(size);
                            slot.float |= float;
                        }
                    }
                } else if base < 31 && base != 29 {
                    here[usize::from(base)].pointer = true;
                }
            }
            match opcode {
                Opcode::SUBS | Opcode::ADDS => last_compare = ops[1..3].iter().filter_map(compared).collect(),
                Opcode::CCMP | Opcode::CCMN => last_compare = ops[0..2].iter().filter_map(compared).collect(),
                Opcode::Bcc(code) if (10..=13).contains(&code) => {
                    for &n in &last_compare {
                        here[n].signed = true;
                    }
                }
                Opcode::CSEL | Opcode::CSINC | Opcode::CSINV | Opcode::CSNEG => {
                    if let Operand::ConditionCode(code) = ops[3]
                        && (10..=13).contains(&code)
                    {
                        for &n in &last_compare {
                            here[n].signed = true;
                        }
                    }
                }
                Opcode::SDIV | Opcode::ASRV => {
                    for n in ops[..3].iter().filter_map(compared) {
                        here[n].signed = true;
                    }
                }
                Opcode::LDRSB | Opcode::LDRSH | Opcode::LDRSW | Opcode::LDURSB | Opcode::LDURSH | Opcode::LDURSW => {
                    if let Some(n) = compared(&ops[0]) {
                        here[n].signed = true;
                    }
                }
                _ => {}
            }
            // A parameter's type comes from the reads before the register is first written (in
            // address order): later values in the register are other variables. The operands
            // read count, without a destination's width.
            let mut read = [Use::default(); 64];
            let mut destination = [Use::default(); 64];
            for (position, operand) in ops.iter().enumerate() {
                let written_here = operand_register(operand).is_some_and(|n| line.writes & (1 << n) != 0);
                note(if position == 0 && written_here { &mut destination } else { &mut read }, operand);
            }
            if !super::is_call(line) {
                returned.merge(destination[0], line.writes & 1 != 0);
            }
            for (register, entry) in here.iter().enumerate() {
                regs[register].merge(*entry, true);
                if written & (1 << register) == 0 {
                    read[register].pointer |= entry.pointer;
                    read[register].signed |= entry.signed;
                    params[register].merge(read[register], line.reads & (1 << register) != 0);
                }
            }
            let narrow = !super::is_call(line)
                && ops.iter().all(|operand| !matches!(operand, Operand::Register(SizeCode::X, _)))
                && matches!(ops[0], Operand::Register(SizeCode::W, _) | Operand::RegisterOrSP(SizeCode::W, _));
            if !narrow {
                whole |= line.writes;
            }
            written |= line.writes;
        }
        Self { regs, params, whole, returned, slots }
    }

    /// The types by the names that the lifter gives registers, parameters and slots.
    pub fn declared(&self) -> crate::c_types::Types {
        let bits = |n: usize| if self.whole & (1 << n) == 0 { 32 } else { 64 };
        let registers = (0..31).map(|n| (format!("x{n}"), Declared { ty: self.ty(n), bits: bits(n) }));
        let parameters = (0..8).map(|n| (super::state::parameter_name(n), Declared { ty: self.param_ty(n), bits: 64 }));
        let slots = self.slots.keys().map(|&at| {
            let name = if at < 0 { format!("local_{:x}", at.unsigned_abs()) } else { format!("stack_{at:x}") };
            (name, Declared { ty: self.slot_type(at), bits: 64 })
        });
        registers.chain(parameters).chain(slots).collect()
    }

    /// The type of the value the function returns in `x0`, by the instructions writing it.
    pub const fn return_ty(&self) -> &'static str {
        ty_of(self.returned, 0)
    }

    /// `x0` or `w0`, as the instructions writing the returned value name it.
    pub fn return_register(&self) -> String {
        name_of(self.returned, 0)
    }

    /// No facts: every register a `u64`, every slot 8 bytes.
    #[cfg(test)]
    pub fn empty() -> Self {
        Self {
            regs: [Use::default(); 64],
            params: [Use::default(); 64],
            whole: u64::MAX,
            returned: Use::default(),
            slots: BTreeMap::new(),
        }
    }

    /// The type of a parameter register, by its uses while it holds the parameter.
    pub fn param_ty(&self, register: usize) -> &'static str {
        ty_of(self.params[register.min(63)], register)
    }

    /// A parameter's type as the header lists it: `ptr` for a pointer.
    pub fn param_short(&self, register: usize) -> &'static str {
        let entry = self.params[register.min(63)];
        if register < 31 && entry.pointer { "ptr" } else { ty_of(entry, register) }
    }

    /// A parameter register as the instructions read it: `w0`, `x1`, `d0`.
    pub fn param_register(&self, register: usize) -> String {
        name_of(self.params[register.min(63)], register)
    }

    /// Whether the register is used as an address.
    pub const fn pointer(&self, register: usize) -> bool {
        register < 31 && self.regs[register].pointer
    }

    /// The C type of a register's variable.
    pub fn ty(&self, register: usize) -> &'static str {
        ty_of(self.regs[register.min(63)], register)
    }

    /// The C type of a stack slot at `at`.
    pub fn slot_type(&self, at: i64) -> &'static str {
        let slot = self.slots.get(&at).copied().unwrap_or_default();
        match (slot.width, slot.float) {
            (1, _) => "u8",
            (2, _) => "u16",
            (4, true) => "f32",
            (4, false) => "u32",
            (16, _) => "u128",
            (_, true) => "f64",
            _ => "u64",
        }
    }
}
