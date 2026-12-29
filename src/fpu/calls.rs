/*
 * XRef — what the functions that x87 code calls do with the stack
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! An import says by its name whether it returns a number in `st(0)`, and a few helpers of the C runtime find
//! their arguments there.

use iced_x86::{FlowControl, Instruction, InstructionInfoFactory, OpKind};

use super::depth::behind;
use super::is_x87;
use crate::image::{Image, Slot};
use crate::scan::{branch_target, decode};

/// How many values a function finds on the stack at most: `_CIpow` takes two.
pub const MOST_PARAMETERS: usize = 2;

/// What a call does with the stack.
#[derive(Clone, Copy, Default)]
pub struct Effect {
    pub takes: usize,
    /// Whether it leaves a number, when that is known.
    pub returns: Option<bool>,
    pub ends: bool,
}

/// The name of the import that `ins` calls or jumps to.
pub fn import<'a>(image: &'a Image, ins: &Instruction) -> Option<&'a str> {
    if ins.op0_kind() == OpKind::Memory {
        let slot = crate::scan::memory_address(ins).and_then(|at| image.slot(at));
        return if let Some(Slot::Import(name)) = slot { Some(name) } else { None };
    }
    crate::runtime::plt_import(image, branch_target(ins)?)
}

/// What the name of an import says: the functions of `math.h` for a `long double`, on 32-bit x86 all of them,
/// and the helpers of the Microsoft runtime, which find their arguments on the stack.
pub fn imported(name: &str) -> Effect {
    let name = name.split('@').next().unwrap_or(name);
    let number = |name: &str| crate::sig::xmm::import_float_sig(name).is_some();
    if let Some(helper) = name.strip_prefix("_CI") {
        let takes = if matches!(helper, "pow" | "fmod" | "atan2") { 2 } else { 1 };
        return Effect { takes, returns: Some(true), ends: false };
    }
    if name.starts_with("_ftol") {
        return Effect { takes: 1, returns: Some(false), ends: false };
    }
    let others = matches!(name, "strtod" | "strtof" | "atof" | "ldexp" | "frexp" | "modf" | "difftime" | "scalbn");
    let short = crate::abi::ptr() == 4 && (number(name) || others);
    let long = name.strip_suffix('l').is_some_and(number)
        || matches!(name, "strtold" | "ldexpl" | "frexpl" | "modfl" | "scalbnl" | "scalbl" | "logbl");
    let ends = crate::callee_meta::import_sig(name).is_some_and(|sig| sig.noreturn);
    Effect { takes: 0, returns: (short || long).then_some(true), ends }
}

/// How many values the function at `start` finds on the stack, as its first instructions show.
pub fn parameters(image: &Image, start: u64) -> usize {
    let Some(function) = image.function_at(start).filter(|function| function.start == start) else { return 0 };
    let Some(code) = image.code(&function) else { return 0 };
    let mut factory = InstructionInfoFactory::new();
    let (mut depth, mut found, mut ended) = (0, 0, false);
    decode(&code[..code.len().min(64)], start, |ins| {
        ended |= ins.flow_control() != FlowControl::Next;
        if ended || !is_x87(ins) {
            return;
        }
        depth = behind(&mut factory, ins, depth).unwrap_or_else(|missing| {
            found += missing;
            behind(&mut factory, ins, depth + missing).unwrap_or(0)
        });
    });
    if found > MOST_PARAMETERS { 0 } else { found }
}
