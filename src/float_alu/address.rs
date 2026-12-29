/*
 * XRef — constants that the code reads through a register
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Free Pascal takes the address of a constant into a register first: `lea rdx, [mask]; andpd xmm1, [rdx]`
//! (#573).

use iced_x86::{CodeSize, FlowControl, Instruction, InstructionInfoFactory, Mnemonic, OpAccess, OpKind, Register};

use crate::c_step::FnCtx;
use crate::expr::State;

/// How far in front of its use the address is looked for.
const NEAR: usize = 16;

/// The base register of the operand in memory, when the address has nothing else but an offset. `[edx]` in code of
/// 64 bits takes a part of the register, and is none.
fn base(ins: &Instruction) -> Option<Register> {
    let memory = (0..ins.op_count()).any(|index| ins.op_kind(index) == OpKind::Memory);
    let plain = ins.memory_index() == Register::None && !matches!(ins.segment_prefix(), Register::FS | Register::GS);
    let base = ins.memory_base();
    let whole = if ins.code_size() == CodeSize::Code32 { base.is_gpr32() } else { base.is_gpr64() };
    (memory && plain && whole).then_some(base)
}

/// `place` and the offset of the operand of `ins` in memory.
fn sum(place: u64, ins: &Instruction) -> u64 {
    let address = place.wrapping_add(ins.memory_displacement64());
    if ins.code_size() == CodeSize::Code32 { address & 0xffff_ffff } else { address }
}

/// The address that `ins` puts into its register: `lea rdx, [mask]`, or `mov edx, offset mask` (#579).
fn brought(ins: &Instruction) -> Option<u64> {
    let register = ins.op0_register();
    match ins.mnemonic() {
        // `lea edx, [mask]` cuts the address.
        Mnemonic::Lea if register.is_gpr32() => crate::scan::memory_address(ins).map(|place| place & 0xffff_ffff),
        Mnemonic::Lea if register.is_gpr64() => crate::scan::memory_address(ins),
        Mnemonic::Mov if register.is_gpr32() || register.is_gpr64() => {
            let place = crate::scan::immediates(ins).next()?;
            Some(if register.is_gpr32() { place & 0xffff_ffff } else { place })
        }
        _ => None,
    }
}

/// The address that the operand of `ins` in memory has in every run: its own, or one that a register holds.
pub fn known(ctx: &FnCtx<'_>, state: &State, ins: &Instruction) -> Option<u64> {
    crate::scan::memory_address(ins).or_else(|| {
        let base = base(ins)?.full_register();
        // One instruction sets the variable, in front of a loop for example.
        let set = || {
            let &(_, web) = state.read_webs.iter().find(|(register, _)| *register == base)?;
            let web = &ctx.ssa.webs[web];
            let once = web.defs.len() == 1 && web.is_param.is_none() && web.init_from_arg.is_none();
            once.then(|| brought(&ctx.ssa.insns[web.defs[0]])).flatten()
        };
        Some(sum(state.rodata_ptrs.get(&base).copied().or_else(set)?, ins))
    })
}

/// Whether `ins` writes a part of `register`, a call among them when the convention gives it the register.
fn writes(factory: &mut InstructionInfoFactory, ins: &Instruction, register: Register) -> bool {
    if matches!(ins.flow_control(), FlowControl::Call | FlowControl::IndirectCall) {
        return crate::abi::VOLATILE.contains(&register);
    }
    factory.info(ins).used_registers().iter().any(|used| {
        used.register().full_register() == register && !matches!(used.access(), OpAccess::Read | OpAccess::CondRead)
    })
}

/// How many instructions a function has at most where [`only`] looks at all of them for one operand.
const MOST: usize = 4096;

/// The address that the only instruction which writes `register` brings there in front of `insns[at]`.
fn only(factory: &mut InstructionInfoFactory, insns: &[Instruction], at: usize, register: Register) -> Option<u64> {
    if insns.len() > MOST {
        return None;
    }
    let mut setters = insns.iter().enumerate().filter(|(_, ins)| writes(factory, ins, register));
    let (first, set) = setters.next()?;
    let restores = |ins: &Instruction| ins.mnemonic() == Mnemonic::Pop;
    let alone = setters.all(|(index, ins)| index > at && restores(ins));
    // Every way to the use goes through it when no jump leads over it.
    let over = |ins: &Instruction| match ins.flow_control() {
        FlowControl::ConditionalBranch | FlowControl::UnconditionalBranch => {
            crate::scan::branch_target(ins).is_some_and(|target| target > insns[first].ip() && target <= insns[at].ip())
        }
        FlowControl::IndirectBranch => true,
        _ => false,
    };
    (alone && first < at && !insns[..first].iter().any(over)).then(|| brought(set)).flatten()
}

/// The same for `insns[at]` without the state of the listing: `lea` sets the register shortly before, and no
/// jump leads in between, as `is_target` says of an instruction.
pub fn before(insns: &[Instruction], at: usize, is_target: &dyn Fn(usize) -> bool) -> Option<u64> {
    let ins = &insns[at];
    if let Some(address) = crate::scan::memory_address(ins) {
        return Some(address);
    }
    let base = base(ins)?;
    let mut factory = InstructionInfoFactory::new();
    for index in (at.saturating_sub(NEAR)..at).rev() {
        let set = &insns[index];
        if is_target(index + 1) || set.flow_control() != FlowControl::Next {
            break;
        }
        if writes(&mut factory, set, base.full_register()) {
            // `lea edx, [..]` cuts the address in code of 64 bits.
            let brings = set.op0_register() == base || set.mnemonic() == Mnemonic::Mov;
            return Some(sum(brought(set).filter(|_| brings)?, ins));
        }
    }
    only(&mut factory, insns, at, base.full_register()).map(|place| sum(place, ins))
}

/// The address in the text of a load from a fixed place: `*(u64 *)(0x4250f8)`.
pub fn in_text(text: &str) -> Option<u64> {
    let (_, address) = text.strip_prefix("*(")?.split_once(" *)")?;
    u64::from_str_radix(crate::brackets::trim_parens(address).strip_prefix("0x")?, 16).ok()
}

#[cfg(test)]
mod tests {
    use super::{before, in_text};
    use iced_x86::{Decoder, DecoderOptions, Instruction};

    fn decoded(bytes: &[u8]) -> Vec<Instruction> {
        Decoder::with_ip(64, bytes, 0x1000, DecoderOptions::NONE).into_iter().collect()
    }

    #[test]
    fn a_register_brings_the_address_of_a_constant() {
        // lea rdx, [rip+0x100]; movapd xmm1, xmm0; andpd xmm1, [rdx+8]
        let code = [0x48, 0x8d, 0x15, 0, 1, 0, 0, 0x66, 0x0f, 0x28, 0xc8, 0x66, 0x0f, 0x54, 0x4a, 0x08];
        let insns = decoded(&code);
        assert_eq!(before(&insns, 2, &|_| false), Some(0x1107 + 8));
        // A loop that begins behind the `lea` has the address too, as nothing else writes the register.
        assert_eq!(before(&insns, 2, &|index| index == 1), Some(0x1107 + 8));
        // lea rdx, [rip+0x100]; andpd xmm1, [rdx]; add rdx, 8
        let steps = [0x48, 0x8d, 0x15, 0, 1, 0, 0, 0x66, 0x0f, 0x54, 0x0a, 0x48, 0x83, 0xc2, 0x08];
        assert_eq!(before(&decoded(&steps), 1, &|index| index == 1), None);
        // je +7; lea rdx, [rip+0x100]; andpd xmm1, [rdx]: the register can have the value of the caller.
        let skipped = [0x74, 0x07, 0x48, 0x8d, 0x15, 0, 1, 0, 0, 0x66, 0x0f, 0x54, 0x0a];
        assert_eq!(before(&decoded(&skipped), 2, &|index| index == 2), None);
        // mov edx, 0x2000; andpd xmm1, [rdx]
        let moved = [0xba, 0, 0x20, 0, 0, 0x66, 0x0f, 0x54, 0x0a];
        assert_eq!(before(&decoded(&moved), 1, &|_| false), Some(0x2000));
        // lea edx, [rip+0x100]; andpd xmm1, [rdx], and lea rdx, [rip+0x100]; andpd xmm1, [edx]
        let short = [0x8d, 0x15, 0, 1, 0, 0, 0x66, 0x0f, 0x54, 0x0a];
        assert_eq!(before(&decoded(&short), 1, &|_| false), None);
        let part = [0x48, 0x8d, 0x15, 0, 1, 0, 0, 0x67, 0x66, 0x0f, 0x54, 0x0a];
        assert_eq!(before(&decoded(&part), 1, &|_| false), None);
        // lea rdx, [rip+0x100]; add rdx, 8; andpd xmm1, [rdx]
        let moved = [0x48, 0x8d, 0x15, 0, 1, 0, 0, 0x48, 0x83, 0xc2, 0x08, 0x66, 0x0f, 0x54, 0x0a];
        assert_eq!(before(&decoded(&moved), 2, &|_| false), None);
    }

    #[test]
    fn only_a_load_from_a_fixed_place_has_an_address() {
        assert_eq!(in_text("*(u64 *)(0x42f8)"), Some(0x42f8));
        assert_eq!(in_text("*(u64 *)0x42f8"), Some(0x42f8));
        assert_eq!(in_text("*(u64 *)(ptr_1 + 8)"), None);
        assert_eq!(in_text("slot_8"), None);
    }
}
