/*
 * XRef — the parameters that a function hands on to a virtual method (#531)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! `Result := IndexOf(Value) >= 0` calls a virtual method with the parameters that the function got. They are
//! in their registers already, so no instruction names them. The methods that the slot holds tell how many the
//! call passes.

use std::collections::BTreeSet;
use std::ops::Range;

use iced_x86::Instruction;

use super::receiver::{Receiver, calls, is_through_table};
use super::slots::{methods, slot_layout};
use crate::image::Image;

/// A slot that more methods share says little of one of them.
const MOST: usize = 256;

/// The calls of `function` through a VMT slot, by their place in `insns`, with the argument registers that
/// every method there reads (a bit for each). `depth` callees lead to the function.
pub fn args(image: &Image, function: &Range<u64>, insns: &[Instruction], depth: usize) -> Vec<(usize, u8)> {
    if crate::abi::ptr() == 4 || !insns.iter().any(is_through_table) {
        return Vec::new();
    }
    let Some(classes) = super::classes(image) else { return Vec::new() };
    let targets: BTreeSet<u64> = insns.iter().filter_map(crate::scan::branch_target).collect();
    let calls = calls(insns.iter(), &targets);
    // In a method the first parameter is an object of its class.
    let named = crate::names::at(image, function.start).and_then(|name| super::method_class(classes, name));
    let is_static = crate::il2cpp::il2cpp(image).is_some_and(|il2cpp| il2cpp.is_static_at(function.start));
    let own = named.filter(|_| !is_static).map(|class| class.vmt);
    let mut found = Vec::new();
    for (index, ins) in insns.iter().enumerate() {
        let Some(&(Receiver::Passed, of_self)) = calls.get(&ins.ip()) else { continue };
        let offset = ins.memory_displacement64();
        if offset < slot_layout(image).0 {
            continue;
        }
        let methods = methods(image, classes, offset, own.filter(|_| of_self));
        if methods.is_empty() || methods.len() > MOST {
            continue;
        }
        let count = crate::sig::least_args(image, &methods, depth + 1);
        if count > 1 {
            found.push((index, u8::try_from((1u32 << count) - 1).unwrap_or(u8::MAX)));
        }
    }
    found
}
