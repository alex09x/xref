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

use iced_x86::{Instruction, Mnemonic, OpKind};

use super::{F32, F64, is_xmm_register, read_only_bytes, rip_memory_address, write_float};
use crate::c_step::FnCtx;
use crate::expr::State;
use crate::image::Image;

/// What a mask does to the low lane of its other operand.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mask {
    Negate,
    Abs,
}

/// The operation of a mask instruction (`xor` negates) and the scalar types it may work on: compilers
/// write `xorps` for a double too, as it is shorter, so the mask decides (#487).
const fn kind(mnemonic: Mnemonic) -> Option<(bool, &'static [&'static str])> {
    match mnemonic {
        Mnemonic::Xorpd | Mnemonic::Vxorpd | Mnemonic::Pxor | Mnemonic::Vpxor => Some((true, &[F64, F32])),
        Mnemonic::Andpd | Mnemonic::Vandpd | Mnemonic::Pand | Mnemonic::Vpand => Some((false, &[F64, F32])),
        Mnemonic::Xorps | Mnemonic::Vxorps => Some((true, &[F32, F64])),
        Mnemonic::Andps | Mnemonic::Vandps => Some((false, &[F32, F64])),
        _ => None,
    }
}

/// The mask the low lane `bits` of a constant make with `xor` (`negate`) or `and`, for a double or
/// a float.
fn mask(bits: u64, ty: &str, negate: bool) -> Option<Mask> {
    let (sign, abs, low) = if ty == F64 {
        (0x8000_0000_0000_0000, 0x7fff_ffff_ffff_ffff, bits)
    } else {
        (0x8000_0000, 0x7fff_ffff, bits & 0xffff_ffff)
    };
    match (negate, low) {
        (true, bits) if bits == sign => Some(Mask::Negate),
        (false, bits) if bits == abs => Some(Mask::Abs),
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
        OpKind::Memory => {
            let address = if ins.is_ip_rel_memory_operand() {
                Some(ins.ip_rel_memory_address())
            } else {
                (ins.memory_base() == iced_x86::Register::None && ins.memory_index() == iced_x86::Register::None)
                    .then(|| ins.memory_displacement64())
            }?;
            constant(ctx.image, address, ty)
        }
        OpKind::Register => {
            let text = state.reg(ins.op_register(index).full_register());
            match text.as_str() {
                "-0.0" | "-0.0f" => Some(if ty == F64 { 0x8000_0000_0000_0000 } else { 0x8000_0000 }),
                _ => {
                    let load = instruction_at(ctx, u64::from_str_radix(text.strip_prefix("fp_")?, 16).ok()?)?;
                    let loads = matches!(
                        super::legacy(load.mnemonic()),
                        Mnemonic::Movsd
                            | Mnemonic::Movss
                            | Mnemonic::Movapd
                            | Mnemonic::Movaps
                            | Mnemonic::Movq
                            | Mnemonic::Movdqa
                            | Mnemonic::Movdqu
                    );
                    (loads && load.op0_register().full_register() == ins.op_register(index).full_register())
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
    let ins = &insns[at];
    let (negate, types) = kind(ins.mnemonic())?;
    let integer = matches!(ins.mnemonic(), Mnemonic::Pxor | Mnemonic::Vpxor | Mnemonic::Pand | Mnemonic::Vpand);
    if integer || ins.op0_kind() != OpKind::Register || !is_xmm_register(ins.op0_register()) {
        return None;
    }
    let sources = if ins.op_count() == 3 { [2, 1] } else { [1, 0] };
    let address = |index: u32| match ins.op_kind(index) {
        OpKind::Memory => crate::scan::memory_address(ins),
        OpKind::Register => {
            let register = ins.op_register(index).full_register();
            let sets = |ins: &&Instruction| ins.op0_register().full_register() == register;
            insns[at.saturating_sub(8)..at].iter().rev().find(sets).and_then(rip_memory_address)
        }
        _ => None,
    };
    types.iter().copied().find(|ty| {
        sources
            .into_iter()
            .filter_map(address)
            .any(|at| constant(image, at, ty).is_some_and(|bits| mask(bits, ty, negate).is_some()))
    })
}

/// Lifts `xorpd`/`andpd` (and the `ps` and VEX forms) with a sign or abs mask: `-x`, `fabs(x)`.
pub fn step(ctx: &FnCtx<'_>, state: &mut State, ins: &Instruction, block: &mut crate::cfg::Block) -> bool {
    let Some((negate, types)) = kind(ins.mnemonic()) else { return false };
    if ins.op0_kind() != OpKind::Register || !is_xmm_register(ins.op0_register()) {
        return false;
    }
    let (left, right) = if ins.op_count() == 3 { (1, 2) } else { (0, 1) };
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
            let bits = operand_constant(ctx, state, ins, mask_index, ty)?;
            Some((mask(bits, ty, negate)?, value_index, ty))
        })
    });
    let Some((mask, value_index, ty)) = found else { return false };
    let value = ctx.op(state, ins, value_index);
    // Integer vector code flips the top bit too (to compare unsigned with signed compares): the
    // integer forms negate only a value pseudo-C holds as a float.
    let integer = matches!(ins.mnemonic(), Mnemonic::Pxor | Mnemonic::Vpxor | Mnemonic::Pand | Mnemonic::Vpand);
    if integer && !(value.starts_with("fp_") || value.trim_end_matches('f').parse::<f64>().is_ok()) {
        return false;
    }
    let expression = match (mask, ty) {
        (Mask::Negate, _) => format!("({})", crate::brackets::negate(&value)),
        (Mask::Abs, F64) => format!("fabs({value})"),
        (Mask::Abs, _) => format!("fabsf({value})"),
    };
    write_float(state, ins, block, &expression, ty);
    true
}

#[cfg(test)]
mod tests {
    use super::{F32, F64, Mask, mask};

    #[test]
    fn sign_and_abs_masks_are_read_from_the_low_lane() {
        assert_eq!(mask(0x8000_0000_0000_0000, F64, true), Some(Mask::Negate));
        assert_eq!(mask(0x7fff_ffff_ffff_ffff, F64, false), Some(Mask::Abs));
        assert_eq!(mask(0x8000_0000_0000_0000, F64, false), None);
        assert_eq!(mask(0x7fff_ffff, F64, false), None);
        assert_eq!(mask(0x8000_0000, F32, true), Some(Mask::Negate));
        // An f32 mask repeated over a 128-bit constant: the low lane is the scalar.
        assert_eq!(mask(0x7fff_ffff_7fff_ffff, F32, false), Some(Mask::Abs));
        assert_eq!(mask(0x1234, F32, true), None);
    }
}
