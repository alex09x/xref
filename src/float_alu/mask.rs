/*
 * XRef — sign and abs masks of scalar floats in pseudo-C (#275)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Compilers negate a double with `xorpd x, [sign mask]` and take its absolute value with
//! `andpd x, [abs mask]` (`xorps`/`andps` and the f32 masks for a float, `vxorpd`/`vandpd` with
//! VEX). The mask is a read-only constant, or a register loaded from one. Its low lane decides:
//! `0x8000_0000_0000_0000` flips the sign, `0x7fff_ffff_ffff_ffff` clears it. Delphi negates with
//! the integer `pxor x, [mask]` and keeps the mask in the code after the function: there the mask
//! decides the type too, and all of its 16 bytes must read as one.

use iced_x86::{Instruction, Mnemonic, OpKind, Register};

use super::{F32, F64, is_xmm_register, read_only_bytes, rip_memory_address, write_float};
use crate::c_step::FnCtx;
use crate::expr::State;
use crate::image::Image;
use crate::sig::xmm::result_width;

/// What a mask does to the low lane of its other operand.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mask {
    Negate,
    Abs,
    /// Only the sign stays: a part of `copysign`.
    Sign,
    /// `-fabs(x)`.
    Below,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Operation {
    Xor,
    And,
    /// The second operand where the bits of the first are not set.
    AndNot,
    Or,
}

/// The operation of a mask instruction and the scalar types it may work on: compilers
/// write `xorps` for a double too, as it is shorter, so the mask decides (#487).
const fn kind(mnemonic: Mnemonic) -> Option<(Operation, &'static [&'static str])> {
    use Mnemonic as M;
    const DOUBLE: &[&str] = &[F64, F32];
    const SINGLE: &[&str] = &[F32, F64];
    match mnemonic {
        M::Xorpd | M::Vxorpd | M::Pxor | M::Vpxor => Some((Operation::Xor, DOUBLE)),
        M::Andpd | M::Vandpd | M::Pand | M::Vpand => Some((Operation::And, DOUBLE)),
        M::Andnpd | M::Vandnpd | M::Pandn | M::Vpandn => Some((Operation::AndNot, DOUBLE)),
        M::Orpd | M::Vorpd | M::Por | M::Vpor => Some((Operation::Or, DOUBLE)),
        M::Xorps | M::Vxorps => Some((Operation::Xor, SINGLE)),
        M::Andps | M::Vandps => Some((Operation::And, SINGLE)),
        M::Andnps | M::Vandnps => Some((Operation::AndNot, SINGLE)),
        M::Orps | M::Vorps => Some((Operation::Or, SINGLE)),
        _ => None,
    }
}

/// Whether `mnemonic` is an operation with the bits of a whole register.
pub const fn joins(mnemonic: Mnemonic) -> bool {
    kind(mnemonic).is_some()
}

/// `pxor` and the like, which work on integers too.
const fn integer(mnemonic: Mnemonic) -> bool {
    use Mnemonic as M;
    matches!(mnemonic, M::Pxor | M::Vpxor | M::Pand | M::Vpand | M::Pandn | M::Vpandn | M::Por | M::Vpor)
}

/// Whether `ins` loads a constant or a number into a register.
pub fn loads(ins: &Instruction) -> bool {
    let moves = matches!(
        super::legacy(ins.mnemonic()),
        Mnemonic::Movsd
            | Mnemonic::Movss
            | Mnemonic::Movddup
            | Mnemonic::Vbroadcastss
            | Mnemonic::Movapd
            | Mnemonic::Movaps
            | Mnemonic::Movupd
            | Mnemonic::Movups
            | Mnemonic::Movq
            | Mnemonic::Vmovq
            | Mnemonic::Movdqa
            | Mnemonic::Movdqu
    );
    moves && ins.op0_kind() == OpKind::Register && ins.op1_kind() == OpKind::Memory && !ins.is_string_instruction()
}

/// Whether the constant at `address` is a mask of the sign.
pub fn is_mask(image: &Image, address: u64) -> bool {
    [F64, F32]
        .into_iter()
        .any(|ty| constant(image, address, ty).is_some_and(|bits| mask(bits, ty, Operation::And).is_some()))
}

/// Whether `ins` is an operation with a number and the mask at `address`, its operand `index`.
pub fn is_masked(image: &Image, ins: &Instruction, index: u32, address: u64) -> bool {
    let Some((operation, types)) = kind(ins.mnemonic()) else { return false };
    let (left, _) = sources(ins);
    (operation != Operation::AndNot || index == left)
        && types.iter().any(|ty| constant(image, address, ty).is_some_and(|bits| mask(bits, ty, operation).is_some()))
}

/// The operands that the instruction reads.
fn sources(ins: &Instruction) -> (u32, u32) {
    if ins.op_count() == 3 { (1, 2) } else { (0, 1) }
}

/// The mask the low lane `bits` of a constant make with `operation`, for a double or a float.
fn mask(bits: u64, ty: &str, operation: Operation) -> Option<Mask> {
    let (sign, abs, low) = if ty == F64 {
        (0x8000_0000_0000_0000, 0x7fff_ffff_ffff_ffff, bits)
    } else {
        (0x8000_0000, 0x7fff_ffff, bits & 0xffff_ffff)
    };
    match (operation, low) {
        (Operation::Xor, bits) if bits == sign => Some(Mask::Negate),
        (Operation::And, bits) if bits == abs => Some(Mask::Abs),
        (Operation::And, bits) if bits == sign => Some(Mask::Sign),
        (Operation::AndNot, bits) if bits == sign => Some(Mask::Abs),
        (Operation::AndNot, bits) if bits == abs => Some(Mask::Sign),
        (Operation::Or, bits) if bits == sign => Some(Mask::Below),
        _ => None,
    }
}

/// The low lane of a constant at `address`: read-only data, or file-backed data that is not code
/// (Free Pascal keeps its typed constants, masks included, in `.data`). A mutable global whose
/// first value is exactly a sign or abs mask, used as one, is not expected.
fn constant(image: &Image, address: u64, ty: &str) -> Option<u64> {
    let width = if ty == F64 { 8 } else { 4 };
    let end = address.checked_add(width as u64)?;
    let in_data = image.metadata.load_segments.iter().any(|segment| {
        !segment.executable
            && address >= segment.va
            && segment.va.checked_add(segment.file_size).is_some_and(|e| end <= e)
    });
    let bytes =
        read_only_bytes(image, address, width).or_else(|| in_data.then(|| image.read(address, width)).flatten());
    let Some(bytes) = bytes else { return whole_mask(image, address, ty) };
    let mut lane = [0_u8; 8];
    lane[..width].copy_from_slice(bytes);
    Some(u64::from_le_bytes(lane))
}

/// The low lane of a 16-byte constant anywhere in the file, code included, when every lane of it
/// is the same sign or abs mask or zero: Delphi keeps its masks in the code after a function, and
/// no instructions read as such a pattern.
fn whole_mask(image: &Image, address: u64, ty: &str) -> Option<u64> {
    let bytes = image.read(address, 16)?;
    let width = if ty == F64 { 8 } else { 4 };
    let lanes: Vec<u64> = bytes
        .chunks(width)
        .map(|chunk| {
            let mut lane = [0_u8; 8];
            lane[..width].copy_from_slice(chunk);
            u64::from_le_bytes(lane)
        })
        .collect();
    let low = *lanes.first()?;
    let masks: &[u64] =
        if ty == F64 { &[0x8000_0000_0000_0000, 0x7fff_ffff_ffff_ffff] } else { &[0x8000_0000, 0x7fff_ffff] };
    (masks.contains(&low) && lanes.iter().all(|&lane| lane == low || lane == 0)).then_some(low)
}

/// The instruction at `ip`.
fn instruction_at(ctx: &FnCtx<'_>, ip: u64) -> Option<Instruction> {
    let bytes = ctx.image.read(ip, 15).or_else(|| ctx.image.read(ip, 8))?;
    let instruction = crate::scan::decoder(bytes, ip).decode();
    (!instruction.is_invalid()).then_some(instruction)
}

/// The low lane of the constant operand `index` holds: a read-only memory operand, or a register
/// whose value pseudo-C named after the load that filled it (`fp_<ip>`), when that load read one.
fn operand_constant(ctx: &FnCtx<'_>, state: &mut State, ins: &Instruction, index: u32, ty: &str) -> Option<u64> {
    match ins.op_kind(index) {
        OpKind::Memory => constant(ctx.image, super::address::known(ctx, state, ins)?, ty),
        OpKind::Register => {
            let register = crate::sig::xmm::xmm_index(ins.op_register(index));
            let held = ctx.xmm_live.zip(register).and_then(|(live, register)| live.masks.at(ins.ip(), register));
            if let Some(address) = held {
                return constant(ctx.image, address, ty);
            }
            let text = state.reg(ins.op_register(index).full_register());
            match text.as_str() {
                "-0.0" | "-0.0f" => Some(if ty == F64 { 0x8000_0000_0000_0000 } else { 0x8000_0000 }),
                _ => {
                    let load = instruction_at(ctx, u64::from_str_radix(text.strip_prefix("fp_")?, 16).ok()?)?;
                    (loads(&load) && load.op0_register().full_register() == ins.op_register(index).full_register())
                        .then(|| rip_memory_address(&load))
                        .flatten()
                        .and_then(|address| constant(ctx.image, address, ty))
                }
            }
        }
        _ => None,
    }
}

/// The type that a mask with a constant in memory gives `insns[at]`: the constant is its operand, or was
/// loaded into its register right before.
pub fn masked_type(image: &Image, insns: &[Instruction], at: usize) -> Option<&'static str> {
    by_constant(image, insns, at).or_else(|| super::select::chosen_type(image, insns, at))
}

/// Whether the instruction that sets `register` before `insns[at]` leaves a number in floating point there.
fn is_number(insns: &[Instruction], at: usize, register: Register) -> bool {
    super::select::last_write(insns, at, register)
        .map(|set| &insns[set])
        .filter(|ins| !ins.is_string_instruction())
        .is_some_and(|ins| super::lifted_type(ins).or_else(|| result_width(ins.mnemonic())).is_some())
}

/// Whether the operand `index` of `insns[at]` is no constant.
fn is_value(image: &Image, insns: &[Instruction], at: usize, index: u32) -> bool {
    let ins = &insns[at];
    let address = if ins.op_kind(index) == OpKind::Memory {
        super::address::before(insns, at, &|_| false)
    } else {
        let load = super::select::last_write(insns, at, ins.op_register(index).full_register());
        load.filter(|&load| loads(&insns[load])).and_then(|load| super::address::before(insns, load, &|_| false))
    };
    !address.is_some_and(|address| is_mask(image, address))
}

/// Whether `ins` leaves more than one number in its `xmm` register: a load of 16 bytes, or an operation with all
/// lanes. What the code puts aside on the stack with all of its register is one number.
fn is_packed(ins: &Instruction) -> bool {
    let name = format!("{:?}", ins.mnemonic()).to_ascii_lowercase();
    let name = name.strip_prefix('v').unwrap_or(&name);
    let moves = super::legacy(ins.mnemonic());
    let moves = matches!(
        moves,
        Mnemonic::Movaps | Mnemonic::Movapd | Mnemonic::Movups | Mnemonic::Movupd | Mnemonic::Movdqa | Mnemonic::Movdqu
    );
    if moves {
        let stack = matches!(ins.memory_base().full_register(), Register::RSP | Register::RBP);
        return ins.op1_kind() == OpKind::Memory && !stack && crate::scan::memory_address(ins).is_none();
    }
    let lanes =
        ["add", "sub", "mul", "div", "min", "max", "sqrt", "unpck", "shuf", "hadd", "round", "cvt", "pshuf", "punpck"];
    let integers = ["padd", "psub", "pmul", "psll", "psrl", "psra", "pcmp"];
    integers.iter().any(|start| name.starts_with(start))
        || lanes.iter().any(|start| name.starts_with(start))
            && (name.ends_with("ps") || name.ends_with("pd") || name.starts_with('p'))
}

/// Whether the operand `index` of `insns[at]` has more than one number, as far as the code right before says.
fn has_lanes(insns: &[Instruction], at: usize, index: u32) -> bool {
    let ins = &insns[at];
    if ins.op_kind(index) == OpKind::Memory {
        let stack = matches!(ins.memory_base().full_register(), Register::RSP | Register::RBP);
        return !stack && ins.memory_size().size() == 16;
    }
    let register = ins.op_register(index).full_register();
    super::select::last_write(insns, at, register).is_some_and(|set| {
        let copied = crate::sig::xmm::is_reg_copy(&insns[set]) && set > 0;
        is_packed(&insns[set]) || copied && has_lanes(insns, set, 1)
    })
}

/// Whether `text` is a value of 16 bytes.
fn is_wide(ctx: &FnCtx<'_>, text: &str) -> bool {
    text.starts_with("*(u128 *)")
        || text.starts_with("((u128)")
        || text.starts_with("wide_")
        || ctx.types.declared_type(text) == Some("u128")
}

/// The 16 bytes of the constant operand `index`.
fn whole_constant(ctx: &FnCtx<'_>, state: &State, ins: &Instruction, index: u32) -> Option<u128> {
    let address = if ins.op_kind(index) == OpKind::Memory {
        super::address::known(ctx, state, ins)?
    } else {
        let register = crate::sig::xmm::xmm_index(ins.op_register(index));
        let held = ctx.xmm_live.zip(register).and_then(|(live, register)| live.masks.at(ins.ip(), register));
        // `movq` loads 8 bytes and clears the others.
        let short = |load: &Instruction| loads(load) && load.memory_size().size() != 16;
        let brings = |load: &Instruction| load.op0_register() == ins.op_register(index);
        if ctx.ssa.insns.iter().any(|load| brings(load) && short(load)) {
            return None;
        }
        held.or_else(|| {
            let load = super::select::last_write(
                &ctx.ssa.insns,
                ctx.ssa.ip_to_idx.get(&ins.ip()).copied()?,
                ins.op_register(index).full_register(),
            )?;
            let load = &ctx.ssa.insns[load];
            loads(load).then(|| rip_memory_address(load)).flatten()
        })?
    };
    Some(u128::from_le_bytes(ctx.image.read(address, 16)?.try_into().ok()?))
}

/// Lifts an operation of a mask with a value of 16 bytes: `movups xmm0, [rdi]; andps xmm0, [mask]` takes the sign
/// from two doubles or from four floats, so it is no `fabs` of one number (#576).
fn with_lanes(
    ctx: &FnCtx<'_>,
    state: &mut State,
    ins: &Instruction,
    (operation, value_index, mask_index): (Operation, u32, u32),
    block: &mut crate::cfg::Block,
) -> bool {
    let value = ctx.op(state, ins, value_index);
    let Some(bits) = whole_constant(ctx, state, ins, mask_index).filter(|_| is_wide(ctx, &value)) else {
        // The register has them, and no text says which.
        crate::bit_ops::comment(ctx, state, ins, block);
        return true;
    };
    let (high, low) = ((bits >> 64) & u128::from(u64::MAX), bits & u128::from(u64::MAX));
    let mask = format!("((u128){high:#x} << 64 | {low:#x})");
    let (not, operator) = match operation {
        Operation::Xor => ("", '^'),
        Operation::And => ("", '&'),
        Operation::AndNot => ("~", '&'),
        Operation::Or => ("", '|'),
    };
    let name = format!("wide_{:x}", ins.ip());
    block.stmts.push(format!("u128 {name} = ({} {operator} {not}{mask});", crate::simplify::grouped(&value)));
    super::select::hold(state, ins.op0_register(), name);
    true
}

fn by_constant(image: &Image, insns: &[Instruction], at: usize) -> Option<&'static str> {
    let ins = &insns[at];
    let (operation, types) = kind(ins.mnemonic())?;
    if ins.op0_kind() != OpKind::Register || !is_xmm_register(ins.op0_register()) {
        return None;
    }
    let (left, right) = sources(ins);
    let mut registers = [right, left].into_iter().filter(|&index| ins.op_kind(index) == OpKind::Register);
    if (left..=right).any(|index| is_value(image, insns, at, index) && has_lanes(insns, at, index)) {
        return None;
    }
    if integer(ins.mnemonic()) && !registers.any(|index| is_number(insns, at, ins.op_register(index).full_register())) {
        return None;
    }
    // Only the few masks behind a register ask for the jumps.
    let is_target = |index: usize| {
        let to = insns[index].ip();
        insns.iter().any(|jump| crate::scan::branch_target(jump) == Some(to))
    };
    let address = |index: u32| match ins.op_kind(index) {
        OpKind::Memory => super::address::before(insns, at, &is_target),
        OpKind::Register => {
            let register = ins.op_register(index).full_register();
            let sets = |ins: &&Instruction| ins.op0_register().full_register() == register;
            insns[at.saturating_sub(8)..at]
                .iter()
                .rev()
                .find(sets)
                .filter(|ins| loads(ins))
                .and_then(rip_memory_address)
        }
        _ => None,
    };
    types.iter().copied().find(|ty| {
        [right, left]
            .into_iter()
            .filter(|&index| operation != Operation::AndNot || index == left)
            .filter_map(address)
            .any(|at| constant(image, at, ty).is_some_and(|bits| mask(bits, ty, operation).is_some()))
    })
}

/// Lifts `xorpd`/`andpd` (and the `ps` and VEX forms) with a sign or abs mask: `-x`, `fabs(x)`.
pub fn step(
    ctx: &FnCtx<'_>,
    state: &mut State,
    ins: &Instruction,
    ins_idx: usize,
    block: &mut crate::cfg::Block,
) -> bool {
    if let Some(address) = ctx.xmm_live.and_then(|live| live.masks.loaded_by(ins)) {
        // The operations with the mask name what they do.
        let bits = constant(ctx.image, address, F64).filter(|&bits| mask(bits, F64, Operation::And).is_some());
        let single = || format!("f32_from_bits({:#x})", constant(ctx.image, address, F32).unwrap_or_default());
        let text = bits.map_or_else(single, |bits| format!("f64_from_bits({bits:#x})"));
        super::select::hold(state, ins.op0_register(), text);
        return true;
    }
    let Some((operation, types)) = kind(ins.mnemonic()) else { return false };
    if ins.op0_kind() != OpKind::Register || !is_xmm_register(ins.op0_register()) {
        return false;
    }
    let (left, right) = sources(ins);
    // `xorpd x, x` zeroes `x`: the caller lifts that idiom.
    let same = |a: u32, b: u32| {
        ins.op_kind(a) == OpKind::Register
            && ins.op_kind(b) == OpKind::Register
            && ins.op_register(a) == ins.op_register(b)
    };
    if same(left, right) {
        return false;
    }
    // The mask is either source: `xorpd x, [mask]`, or `movsd m, [mask]; xorpd m, x`.
    let found = types.iter().find_map(|&ty| {
        [(right, left), (left, right)].into_iter().find_map(|(mask_index, value_index)| {
            if operation == Operation::AndNot && mask_index != left {
                return None;
            }
            let bits = operand_constant(ctx, state, ins, mask_index, ty)?;
            Some((mask(bits, ty, operation)?, value_index, ty))
        })
    });
    let Some((mask, value_index, ty)) = found else { return false };
    let value = ctx.op(state, ins, value_index);
    if is_wide(ctx, &value) || !value.starts_with("fp_") && has_lanes(&ctx.ssa.insns, ins_idx, value_index) {
        let mask_index = if value_index == left { right } else { left };
        return with_lanes(ctx, state, ins, (operation, value_index, mask_index), block);
    }
    // Integer vector code flips the top bit too (to compare unsigned with signed compares): the
    // integer forms negate only a value pseudo-C holds as a float.
    let number = || {
        value.starts_with("fp_")
            || value.trim_end_matches('f').parse::<f64>().is_ok()
            || matches!(ctx.types.declared_type(&value), Some(F64 | F32))
            || ins.op_kind(value_index) == OpKind::Register
                && is_number(&ctx.ssa.insns, ins_idx, ins.op_register(value_index).full_register())
    };
    if integer(ins.mnemonic()) && !number() {
        return false;
    }
    if mask == Mask::Sign {
        let text = super::select::sign(&value, ty);
        super::select::hold(state, ins.op0_register(), text);
        return true;
    }
    let expression = match (mask, ty) {
        (Mask::Negate, _) => format!("({})", crate::brackets::negate(&value)),
        (Mask::Abs, F64) => format!("fabs({value})"),
        (Mask::Sign, _) => return false,
        (Mask::Abs, _) => format!("fabsf({value})"),
        (Mask::Below, F64) => format!("(-fabs({value}))"),
        (Mask::Below, _) => format!("(-fabsf({value}))"),
    };
    write_float(ctx, state, ins, block, &expression, ty);
    true
}

#[cfg(test)]
mod tests {
    use super::{F32, F64, Mask, Operation, mask};

    #[test]
    fn sign_and_abs_masks_are_read_from_the_low_lane() {
        assert_eq!(mask(0x8000_0000_0000_0000, F64, Operation::Xor), Some(Mask::Negate));
        assert_eq!(mask(0x7fff_ffff_ffff_ffff, F64, Operation::And), Some(Mask::Abs));
        assert_eq!(mask(0x8000_0000_0000_0000, F64, Operation::And), Some(Mask::Sign));
        assert_eq!(mask(0x7fff_ffff, F64, Operation::And), None);
        assert_eq!(mask(0x8000_0000, F32, Operation::Xor), Some(Mask::Negate));
        assert_eq!(mask(0x8000_0000_0000_0000, F64, Operation::AndNot), Some(Mask::Abs));
        assert_eq!(mask(0x8000_0000_0000_0000, F64, Operation::Or), Some(Mask::Below));
        // An f32 mask repeated over a 128-bit constant: the low lane is the scalar.
        assert_eq!(mask(0x7fff_ffff_7fff_ffff, F32, Operation::And), Some(Mask::Abs));
        assert_eq!(mask(0x1234, F32, Operation::Xor), None);
    }
}
