/*
 * XRef — the arguments of a call that reaches one of several functions
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A virtual call reaches the methods of several classes. It passes as many arguments as they are declared
//! with, which is no less than each of them reads.

use std::ops::Range;

use iced_x86::{FlowControl, Mnemonic, OpKind, Register};

use super::{FnSig, fn_sig, known_sig};
use crate::expr::ABI_ARGS;
use crate::image::Image;
use crate::scan::{branch_target, decode};

/// Whether a function that reads no argument does nothing but return, or never leaves (`abstract error`): it
/// says nothing of the arguments it gets.
fn is_stub(image: &Image, code: &Range<u64>) -> bool {
    let (mut works, mut leaves) = (false, false);
    decode(image.code(code).unwrap_or_default(), code.start, |ins| {
        leaves |= matches!(ins.flow_control(), FlowControl::Return | FlowControl::IndirectBranch)
            || branch_target(ins).is_some_and(|to| !code.contains(&to)) && ins.flow_control() != FlowControl::Call;
        let frame = ins.op0_kind() == OpKind::Register
            && matches!(ins.op0_register().full_register(), Register::RSP | Register::RBP);
        works |=
            !frame && !matches!(ins.mnemonic(), Mnemonic::Ret | Mnemonic::Endbr64 | Mnemonic::Nop | Mnemonic::Leave);
    });
    !works || !leaves
}

/// How many integer arguments a call that reaches one of `targets` passes: as many as the one that reads
/// the most. None when a target does not tell, since it has unknown calls of its own or takes arguments on
/// the stack, and when all are stubs.
pub fn most_args(image: &Image, targets: impl Iterator<Item = u64>) -> Option<usize> {
    let mut most = None;
    for target in targets {
        let code = image.function_at(target).filter(|code| code.start == target)?;
        let sig = fn_sig(image, &code);
        if sig.regs.is_empty() && is_stub(image, &code) {
            continue;
        }
        if !sig.exact || !sig.stack.types.is_empty() {
            return None;
        }
        most = most.max(Some(in_registers(&sig)));
    }
    most
}

/// In how many registers a call that reaches each of `targets` passes integer arguments for certain: as many
/// as the one that reads the least. `depth` callees lead here.
pub fn least_args(image: &Image, targets: &[u64], depth: usize) -> usize {
    let mut least = None;
    for &target in targets {
        let Some(code) = image.function_at(target).filter(|code| code.start == target) else { return 0 };
        let sig = known_sig(image, &code, depth);
        if sig.regs.is_empty() && is_stub(image, &code) {
            continue;
        }
        let count = in_registers(&sig);
        if count == 0 {
            return 0;
        }
        least = Some(least.map_or(count, |known: usize| known.min(count)));
    }
    least.unwrap_or(0)
}

/// The number of registers up to the last one that the function reads.
fn in_registers(sig: &FnSig) -> usize {
    let places = sig.regs.iter().filter_map(|reg| ABI_ARGS.iter().position(|arg| arg == reg));
    places.max().map_or(0, |last| last + 1)
}
