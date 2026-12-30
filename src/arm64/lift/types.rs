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

use yaxpeax_arm::armv8::a64::{Instruction, Opcode, Operand, SIMDSizeCode, SizeCode};

use super::access::{Regs, is_pair_load};
use super::insn::{memory_type, width};
use crate::c_types::Declared;

mod infer;

/// How the instructions use one register.
#[derive(Clone, Copy, Default)]
#[allow(clippy::struct_excessive_bools)] // Independent observations, merged by `|`.
pub struct Use {
    narrow: bool,
    wide: bool,
    pointer: bool,
    /// Something computes with it that takes no address: a mask, a product, a shift.
    number: bool,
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
    /// Something takes it as an integer: with a number in it, too, it has the bits of that.
    integer: bool,
    /// The widths of the accesses: 8 and 16 bytes have the bits 8 and 16.
    widths: u8,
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
    /// Whether it holds addresses, and no numbers beside them (#566). A comparison with a sign takes no address.
    const fn is_address(self) -> bool {
        self.pointer && !self.narrow && !self.number && !self.signed
    }

    /// Add what another use says; widths and pointer use only with `widths`.
    const fn merge(&mut self, other: Self, widths: bool) {
        self.signed |= other.signed;
        if widths {
            self.narrow |= other.narrow;
            self.wide |= other.wide;
            self.pointer |= other.pointer;
            self.number |= other.number;
            self.single |= other.single;
            self.double |= other.double;
            self.vector |= other.vector;
        }
    }
}

/// The C type of a register used as `entry` says.
const fn ty_of(entry: Use, register: usize) -> &'static str {
    if register >= 32 {
        // The vectors have a variable of their own.
        return match (entry.single, entry.double) {
            (true, false) => "f32",
            (false, false) if entry.vector => "u128",
            _ => "f64",
        };
    }
    if entry.pointer {
        // An address and a number have 64 bits together.
        return if entry.is_address() { "const void *" } else { "u64" };
    }
    match (entry.narrow && !entry.wide, entry.signed) {
        (true, true) => "i32",
        (true, false) => "u32",
        (false, true) => "i64",
        (false, false) => "u64",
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

/// The general registers that `instruction` computes with as numbers.
fn numbers(instruction: &Instruction) -> impl Iterator<Item = usize> + '_ {
    use Opcode as O;
    let ops = &instruction.operands;
    // `mov x8, x0` is an `orr` with the zero register.
    let moves = instruction.opcode == O::ORR && matches!(ops[1], Operand::Register(_, 31));
    let all = !moves
        && matches!(
            instruction.opcode,
            O::AND
                | O::ANDS
                | O::ORR
                | O::EOR
                | O::BIC
                | O::BICS
                | O::ORN
                | O::EON
                | O::MADD
                | O::MSUB
                | O::SDIV
                | O::UDIV
                | O::LSLV
                | O::LSRV
                | O::ASRV
                | O::RORV
                | O::UBFM
                | O::SBFM
                | O::BFM
                | O::EXTR
                | O::CLZ
                | O::RBIT
                | O::REV
                | O::LDRSW
                | O::LDURSW
        );
    ops.iter().filter_map(move |operand| match *operand {
        // An index, or a part of a sum that is shifted first.
        Operand::RegRegOffset(_, index, ..) if index < 31 => Some(usize::from(index)),
        Operand::RegShift(_, amount, _, n) if (all || amount > 0) && n < 31 => Some(usize::from(n)),
        _ if all => compared(operand),
        _ => None,
    })
}

/// Record the registers of `instruction` as numbers of the type `ty`.
fn note_numbers(regs: &mut [Use; 64], instruction: &Instruction, ty: &str) {
    for register in instruction.operands.iter().filter_map(operand_register).filter(|&register| register >= 32) {
        if ty == "f32" { regs[register].single = true } else { regs[register].double = true }
    }
}

/// The base register and the offset of an operand in memory.
fn memory(operand: &Operand) -> Option<(u16, i64)> {
    match *operand {
        Operand::RegPreIndex(base, offset, _) => Some((base, i64::from(offset))),
        Operand::RegPostIndex(base, _) | Operand::RegRegOffset(base, ..) | Operand::RegPostIndexReg(base, _) => {
            Some((base, 0))
        }
        _ => None,
    }
}

/// Records the slots from `start` on that a load or a store of `instruction` takes.
fn note_slots(slots: &mut BTreeMap<i64, Slot>, instruction: &Instruction, start: i64) {
    let (opcode, first) = (instruction.opcode, &instruction.operands[0]);
    let size = width(memory_type(opcode, first));
    let pair = matches!(opcode, Opcode::STP | Opcode::STNP) || is_pair_load(opcode);
    let count = if pair { 2 } else { 1 };
    for at in (0..count).map(|k| start + k * size) {
        let slot = slots.entry(at).or_default();
        slot.width = slot.width.max(size);
        slot.widths |= u8::try_from(size).unwrap_or(16);
        // 16 bytes are a copy of a structure.
        let float = matches!(first, Operand::SIMDRegister(..));
        slot.float |= float && size < 16;
        slot.integer |= !float;
    }
}

/// The slots where a move of 16 bytes is two of 8 become two (#568).
fn split(slots: &mut BTreeMap<i64, Slot>) {
    let mut frame = BTreeMap::new();
    for (&at, slot) in &*slots {
        let mut known = crate::stack_frame::StackSlot::at(at);
        known.widths_mask = slot.widths;
        frame.insert(at, known);
    }
    let moves = slots.iter().filter(|(_, slot)| slot.widths & 16 != 0).map(|(&at, _)| at).collect();
    for at in crate::wide_slots::split(&mut frame, &moves) {
        for half in [at, at + 8] {
            slots.entry(half).or_default().width = 8;
        }
    }
}

impl Facts {
    /// The same with `registers` that hold numbers, too.
    pub fn with_numbers(mut self, registers: Regs) -> Self {
        for register in (0..31).filter(|register| registers & (1 << register) != 0) {
            self.regs[register].number = true;
        }
        self
    }

    /// The registers of `parameters` that take longer values than the parameter, `mov x0, x9` behind the last
    /// read of `w0`, or numbers where the parameter is an address. The parameter is another variable there.
    pub fn apart(&self, parameters: Regs) -> Regs {
        let short = |ty: &str| matches!(ty, "u32" | "i32" | "f32");
        let longer = |n: usize| short(self.param_ty(n)) && !short(self.ty(n));
        let number = |n: usize| n < 31 && self.params[n].is_address() && !self.regs[n].is_address();
        let apart = (0..64).filter(|&n| parameters & (1 << n) != 0 && (longer(n) || number(n)));
        apart.fold(0, |set, n| set | 1 << n)
    }

    /// The types by the names that the lifter gives registers, parameters and slots. The registers `shared` are
    /// parameters in one variable.
    pub fn declared(&self, shared: Regs) -> crate::c_types::Types {
        let bits = |n: usize| if self.whole & (1 << n) == 0 { 32 } else { 64 };
        let ty = |n: usize| if shared & (1 << n) == 0 { self.ty(n) } else { self.param_ty(n) };
        let registers = (0..31).map(|n| (format!("x{n}"), Declared { ty: ty(n), bits: bits(n) }));
        let numbers = (0..32).map(|n| (format!("v{n}"), Declared { ty: ty(32 + n), bits: 64 }));
        let vectors = (0..32).map(|n| (format!("q{n}"), Declared { ty: "u128", bits: 128 }));
        let parameters = (0..8).map(|n| (super::state::parameter_name(n), Declared { ty: self.param_ty(n), bits: 64 }));
        let slots = self.slots.keys().map(|&at| {
            let name = if at < 0 { format!("local_{:x}", at.unsigned_abs()) } else { format!("stack_{at:x}") };
            (name, Declared { ty: self.slot_type(at), bits: 64 })
        });
        registers.chain(numbers).chain(vectors).chain(parameters).chain(slots).collect()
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
        if register < 31 && entry.is_address() { "ptr" } else { ty_of(entry, register) }
    }

    /// A parameter register as the instructions read it: `w0`, `x1`, `d0`.
    pub fn param_register(&self, register: usize) -> String {
        name_of(self.params[register.min(63)], register)
    }

    /// Whether the register is used as an address.
    pub const fn pointer(&self, register: usize) -> bool {
        register < 31 && self.regs[register].is_address()
    }

    /// The SIMD registers that have vectors in one place and numbers in another.
    pub fn shared_simd(&self) -> Regs {
        let shared = |&n: &usize| self.regs[n].vector && (self.regs[n].single || self.regs[n].double);
        (32..64).filter(shared).fold(0, |set, n| set | 1 << n)
    }

    /// The C type of a register's variable.
    pub fn ty(&self, register: usize) -> &'static str {
        ty_of(self.regs[register.min(63)], register)
    }

    /// The C type of a stack slot at `at`.
    pub fn slot_type(&self, at: i64) -> &'static str {
        let slot = self.slots.get(&at).copied().unwrap_or_default();
        match (slot.width, slot.float && !slot.integer) {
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
