/*
 * xref — Ultra blazing fast cross-references of an x86-64 ELF binary
 * Copyright (c) 2026 Alexander Panasenko
 *
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! How a jump table turns an enum value into its index: the tag load feeding the dispatch, its
//! width, and the niche bias (`mov rax,[x]; sub rax,K; mov ecx,D; cmovae rcx,rax`).

use std::ops::Range;

use iced_x86::{Instruction, Mnemonic, OpKind, Register};

use crate::image::Image;
use crate::scan::decode;

/// How many instructions before the dispatch the tag load may be.
const LOOKBACK: usize = 24;

/// The enum tag a jump table dispatches on: `index = tag - bias`, except the `dataful` index,
/// which the niche encoding gives every tag below `bias` (the variant holding the payload).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tag {
    /// Bytes of the tag load: 1, 2, 4 or 8.
    pub width: usize,
    pub base: Register,
    pub displacement: u64,
    pub bias: u64,
    pub dataful: Option<u64>,
}

impl Tag {
    /// The tag value stored for a variant index, or `None` for the dataful variant.
    pub fn value(&self, index: usize) -> Option<u64> {
        let index = index as u64;
        if self.dataful == Some(index) {
            return None;
        }
        Some(index.wrapping_add(self.bias) & self.mask())
    }

    pub const fn mask(&self) -> u64 {
        if self.width >= 8 { u64::MAX } else { (1u64 << (self.width * 8)) - 1 }
    }

    pub const fn type_name(&self) -> &'static str {
        match self.width {
            1 => "u8",
            2 => "u16",
            4 => "u32",
            _ => "u64",
        }
    }
}

/// The tag behind the dispatch at `dispatch` (`movsxd rX, [rT+rI*4]`) of `function`.
pub fn tag_of(image: &Image, function: &Range<u64>, dispatch: u64) -> Option<Tag> {
    let bytes = image.code(function)?;
    let mut before: Vec<Instruction> = Vec::new();
    let mut found = None;
    decode(bytes, function.start, |instruction| {
        if found.is_some() {
            return;
        }
        if instruction.ip() == dispatch {
            found = Some(*instruction);
        } else {
            before.push(*instruction);
        }
    });
    let dispatch = found?;
    let window = &before[before.len().saturating_sub(LOOKBACK)..];
    trace_back(window, dispatch.memory_index().full_register())
}

/// The bias of a tag kept in the niche of a capacity or a length: their values are below the sign
/// bit, so the compiler numbers the other variants from it and takes it off with an `xor`.
const SIGN: u64 = 1 << 63;

/// Whether `instruction` writes `register`.
fn writes(instruction: &Instruction, register: Register) -> bool {
    instruction.op_count() > 0
        && instruction.op0_kind() == OpKind::Register
        && instruction.op0_register().full_register() == register
        && !reads_only(instruction.mnemonic())
}

/// Whether `register` holds the sign bit after `earlier`: its last write there is
/// `mov r, 0x8000000000000000`.
fn holds_sign_bit(earlier: &[Instruction], register: Register) -> bool {
    let last = earlier.iter().rev().find(|i| writes(i, register));
    last.is_some_and(|i| i.mnemonic() == Mnemonic::Mov && i.op1_kind() == OpKind::Immediate64 && i.immediate(1) == SIGN)
}

/// The constant `register` holds after `earlier`: its last write there is `mov r, K`, with no
/// call or jump after it.
fn constant(earlier: &[Instruction], register: Register) -> Option<u64> {
    let last = earlier.iter().rev().take_while(|i| !is_barrier(i)).find(|i| writes(i, register))?;
    (last.mnemonic() == Mnemonic::Mov && is_immediate(last.op1_kind())).then(|| last.immediate(1))
}

/// The index in `earlier` of the 64-bit load that gave `register` the value it has after it,
/// through moves between registers.
fn load_of(earlier: &[Instruction], register: Register) -> Option<usize> {
    let mut track = register;
    for (at, instruction) in earlier.iter().enumerate().rev() {
        if !writes(instruction, track) {
            if is_barrier(instruction) {
                return None;
            }
            continue;
        }
        match (instruction.mnemonic(), instruction.op1_kind()) {
            (Mnemonic::Mov, OpKind::Memory) if instruction.memory_size().size() == 8 => return Some(at),
            (Mnemonic::Mov, OpKind::Register) if instruction.op1_register().size() == 8 => {
                track = instruction.op1_register();
            }
            _ => return None,
        }
    }
    None
}

/// The side of `xor a, b` that is the tag: the other one holds the sign bit.
fn tag_side(earlier: &[Instruction], a: Register, b: Register) -> Option<Register> {
    if holds_sign_bit(earlier, a) { Some(b) } else { holds_sign_bit(earlier, b).then_some(a) }
}

/// Where the flags a conditional move tested must have come from.
#[derive(Clone, Copy)]
enum Flags {
    /// `sub rS, K` of this register: `cmovae` keeps the default when it borrows.
    Borrow(Register),
    /// `test rT, rT`: `cmovs` and `cmovns` go by the sign of the tag.
    Sign,
}

impl Flags {
    /// Whether `instruction` sets the flags this way. For the sign, the register it tests against
    /// itself is its first operand.
    fn set_by(self, instruction: &Instruction) -> bool {
        if instruction.op0_kind() != OpKind::Register {
            return false;
        }
        let first = instruction.op0_register();
        match self {
            Self::Borrow(source) => {
                let subtracts = instruction.mnemonic() == Mnemonic::Sub && is_immediate(instruction.op1_kind());
                subtracts && first.full_register() == source
            }
            Self::Sign => {
                let itself = instruction.op1_kind() == OpKind::Register && instruction.op1_register() == first;
                instruction.mnemonic() == Mnemonic::Test && itself && first.size() == 8
            }
        }
    }
}

/// The tag a load of the tracked register reads, unless it is indexed or relative to `rip`.
fn loaded(instruction: &Instruction, bias: u64, dataful: Option<u64>) -> Option<Tag> {
    if instruction.is_ip_rel_memory_operand() || instruction.memory_index() != Register::None {
        return None;
    }
    let width = instruction.memory_size().size();
    matches!(width, 1 | 2 | 4 | 8).then(|| Tag {
        width,
        base: instruction.memory_base(),
        displacement: instruction.memory_displacement64(),
        bias,
        dataful,
    })
}

/// Walks back from the dispatch through the moves and adjustments of the index register to the load.
fn trace_back(window: &[Instruction], index: Register) -> Option<Tag> {
    let (mut track, mut bias, mut dataful, mut default_reg) = (index, 0u64, None, None);
    // After a conditional move: where the flags it tested must have come from.
    let mut flags: Option<Flags> = None;
    // The `test` a `cmovs` or `cmovns` went by and the register it tested: that register must
    // hold the tag there, as the load traced to left it.
    let mut tested: Option<(usize, Register)> = None;
    for (at, instruction) in window.iter().enumerate().rev() {
        if let Some(wanted) = flags
            && instruction.rflags_modified() != 0
        {
            // Any other condition, or other flags, is not a niche decode.
            if !wanted.set_by(instruction) {
                return None;
            }
            if matches!(wanted, Flags::Sign) {
                tested = Some((at, instruction.op0_register()));
            }
            flags = None;
        }
        if instruction.op_count() == 0 || instruction.op0_kind() != OpKind::Register {
            if is_barrier(instruction) {
                return None;
            }
            continue;
        }
        let written = instruction.op0_register().full_register();
        if default_reg == Some(written)
            && instruction.mnemonic() == Mnemonic::Mov
            && is_immediate(instruction.op1_kind())
        {
            dataful = Some(instruction.immediate(1));
            default_reg = None;
            continue;
        }
        if default_reg == Some(written) && !reads_only(instruction.mnemonic()) {
            // The default index is computed, not a constant: the dataful index is unknown.
            return None;
        }
        if written != track || reads_only(instruction.mnemonic()) {
            if is_barrier(instruction) {
                return None;
            }
            continue;
        }
        match (instruction.mnemonic(), instruction.op1_kind()) {
            (Mnemonic::Movzx | Mnemonic::Mov | Mnemonic::Movsx | Mnemonic::Movsxd, OpKind::Memory) => {
                // The sign a `cmovs` went by must be the sign of what this load read, before the
                // bit came off. A default set before the load must be a constant.
                let own_sign = tested.is_none_or(|(test, register)| load_of(&window[..test], register) == Some(at));
                if flags.is_some() || !own_sign {
                    return None;
                }
                let dataful = match default_reg {
                    Some(register) => Some(constant(&window[..at], register)?),
                    None => dataful,
                };
                return loaded(instruction, bias, dataful);
            }
            (Mnemonic::Mov | Mnemonic::Movzx, OpKind::Register) => track = instruction.op1_register().full_register(),
            (Mnemonic::Sub, kind) if is_immediate(kind) => bias = bias.wrapping_add(instruction.immediate(1)),
            (Mnemonic::Add, kind) if is_immediate(kind) => bias = bias.wrapping_sub(instruction.immediate(1)),
            (Mnemonic::Lea, OpKind::Memory) if instruction.memory_index() == Register::None => {
                bias = bias.wrapping_sub(instruction.memory_displacement64());
                track = instruction.memory_base().full_register();
            }
            (Mnemonic::Cmovae, OpKind::Register) => {
                // The niche decode `sub rS, K; mov rI, D; cmovae rI, rS`: rI keeps D (the dataful
                // index) when the subtraction borrows, i.e. for every tag below K.
                default_reg = Some(written);
                track = instruction.op1_register().full_register();
                flags = Some(Flags::Borrow(track));
            }
            (Mnemonic::Cmovs, OpKind::Register) => {
                // The niche above the sign bit, `xor rN, rT; test rT, rT; mov rI, D; cmovs rI, rN`
                // with the sign bit in rN: rI keeps D for every tag below it.
                default_reg = Some(written);
                track = instruction.op1_register().full_register();
                flags = Some(Flags::Sign);
            }
            (Mnemonic::Cmovns, OpKind::Register) => {
                // The same decode the other way round, `cmovns rN, rD`: rN gives way to D.
                default_reg = Some(instruction.op1_register().full_register());
                flags = Some(Flags::Sign);
            }
            (Mnemonic::Xor, OpKind::Register) if instruction.op0_register().size() == 8 => {
                // `tag ^ 0x8000000000000000` is `tag - 0x8000000000000000`; a 32-bit `xor` leaves
                // bit 63 alone.
                track = tag_side(&window[..at], track, instruction.op1_register().full_register())?;
                bias = bias.wrapping_add(SIGN);
            }
            _ => return None,
        }
    }
    None
}

const fn is_immediate(kind: OpKind) -> bool {
    matches!(
        kind,
        OpKind::Immediate8
            | OpKind::Immediate8to32
            | OpKind::Immediate8to64
            | OpKind::Immediate32
            | OpKind::Immediate32to64
    )
}

const fn reads_only(mnemonic: Mnemonic) -> bool {
    matches!(mnemonic, Mnemonic::Cmp | Mnemonic::Test | Mnemonic::Bt | Mnemonic::Push)
}

/// A jump, call or return between the load and the dispatch ends the straight-line trace; a
/// conditional branch (the bounds check before a dispatch) falls through to it.
fn is_barrier(instruction: &Instruction) -> bool {
    use iced_x86::FlowControl;
    !matches!(instruction.flow_control(), FlowControl::Next | FlowControl::ConditionalBranch)
}
