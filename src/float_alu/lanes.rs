/*
 * XRef — masks of the sign for more than one number
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! `andps xmm0, [mask]` is `fabs` of one number, of two doubles or of four floats: only what the register holds
//! says which. With more than one number it is an operation with 16 bytes (#576).

use iced_x86::{Instruction, Mnemonic, OpKind, Register};

use super::mask::{Operation, loads};
use super::rip_memory_address;
use crate::c_step::FnCtx;
use crate::expr::State;
use crate::image::Image;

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
pub(super) fn has_lanes(insns: &[Instruction], at: usize, index: u32) -> bool {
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
pub(super) fn is_wide(ctx: &FnCtx<'_>, text: &str) -> bool {
    text.starts_with("*(u128 *)")
        || text.starts_with("((u128)")
        || text.starts_with("wide_")
        || ctx.types.declared_type(text) == Some("u128")
}

/// The 16 bytes that `load` leaves in its register from the constant at `address`: `movddup` and `vbroadcastss`
/// repeat it, `movq` clears what is above.
fn loaded_lanes(image: &Image, load: &Instruction, address: u64) -> Option<u128> {
    let size = load.memory_size().size();
    let mut bytes = [0_u8; 16];
    bytes.get_mut(..size)?.copy_from_slice(image.read(address, size)?);
    let bits = u128::from_le_bytes(bytes);
    let repeats = matches!(super::legacy(load.mnemonic()), Mnemonic::Movddup | Mnemonic::Vbroadcastss);
    let copies = if repeats { 16 / size.max(1) } else { 1 };
    Some((0..copies).fold(0, |all, copy| all | bits << (copy * size * 8)))
}

/// The 16 bytes of the constant operand `index`.
fn whole_constant(ctx: &FnCtx<'_>, state: &State, ins: &Instruction, index: u32) -> Option<u128> {
    if ins.op_kind(index) == OpKind::Memory {
        return loaded_lanes(ctx.image, ins, super::address::known(ctx, state, ins)?);
    }
    let insns = &ctx.ssa.insns;
    let register = ins.op_register(index);
    let live = ctx.xmm_live.zip(crate::sig::xmm::xmm_index(register));
    let held = live.and_then(|(live, register)| Some((live, live.masks.at(ins.ip(), register)?)));
    if let Some((live, address)) = held {
        // Each load of the constant leaves the same.
        let mut lanes = insns.iter().filter(|load| live.masks.loaded_by(load) == Some(address));
        let first = loaded_lanes(ctx.image, lanes.next()?, address)?;
        return lanes.all(|load| loaded_lanes(ctx.image, load, address) == Some(first)).then_some(first);
    }
    let at = ctx.ssa.ip_to_idx.get(&ins.ip()).copied()?;
    let load = &insns[super::select::last_write(insns, at, register.full_register())?];
    loads(load).then(|| loaded_lanes(ctx.image, load, rip_memory_address(load)?)).flatten()
}

/// Lifts an operation of a mask with a value of 16 bytes: `movups xmm0, [rdi]; andps xmm0, [mask]` takes the sign
/// from two doubles or from four floats, so it is no `fabs` of one number (#576).
pub(super) fn with_lanes(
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
