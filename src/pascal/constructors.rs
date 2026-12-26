/*
 * xref — Ultra blazing fast cross-references of an x86-64 ELF binary
 * Copyright (c) 2026 Alexander Panasenko
 *
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! What a call returns an object of: a function whose DWARF says so, and a constructor that is given a
//! class and makes the object (`TCircle.Create`, `fn_412aa0(TCircle, 1)` in the listing). A
//! constructor compares its second argument with 1 and then calls `NewInstance` of the class (#469).

use std::collections::{HashMap, HashSet};

use iced_x86::{FlowControl, Mnemonic, OpKind, Register};

use super::Classes;
use super::typed::Value;
use crate::image::Image;
use crate::image_format::Pascal;

/// `vmtNewInstance` on a 64-bit target.
const NEW_INSTANCE: u64 = 0x68;
/// Where the comparison and the call stand at the start of a constructor.
const HEAD: usize = 24;

/// The functions whose calls give an object, by the names the pseudo-C calls them by.
#[derive(Default)]
pub struct Calls {
    /// The class each returns an object of, by VMT.
    pub results: HashMap<String, u64>,
    /// Those that make an object of the class they are given.
    pub constructors: HashSet<String>,
}

/// Whether the code at `start` begins as a constructor of Free Pascal does, or its name says so.
fn is_constructor(image: &Image, start: u64) -> bool {
    if crate::names::c_ident_at(image, start)
        .is_some_and(|name| name.rsplit('.').next().is_some_and(|last| last.eq_ignore_ascii_case("create")))
    {
        return true;
    }
    if image.metadata.pascal != Pascal::Fpc {
        return false;
    }
    let Some(code) = image.function_at(start).and_then(|function| image.code(&function)) else { return false };
    let mut compared = false;
    for ins in crate::scan::decoder(code, start).iter().take(HEAD) {
        let second = ins.op0_kind() == OpKind::Memory || ins.op0_register().full_register() == Register::RSI;
        compared |= ins.mnemonic() == Mnemonic::Cmp && second && crate::scan::immediates(&ins).next() == Some(1);
        if ins.flow_control() == FlowControl::IndirectCall {
            return compared && ins.memory_base() != Register::None && ins.memory_displacement64() == NEW_INSTANCE;
        }
        if matches!(ins.flow_control(), FlowControl::Call | FlowControl::Return) {
            return false;
        }
    }
    false
}

impl Calls {
    /// What the calls of the function at `start` give.
    pub fn of(image: &Image, classes: &Classes, start: u64) -> Self {
        let function = image.function_at(start);
        let mut targets = HashSet::new();
        if let Some(code) = function.as_ref().and_then(|function| image.code(function)) {
            crate::scan::decode(code, start, |ins| {
                if ins.flow_control() == FlowControl::Call {
                    targets.extend(crate::graph::call_target(image, ins));
                }
            });
        }
        let constructors = targets
            .into_iter()
            .filter(|&target| is_constructor(image, target))
            .map(|target| crate::names::c_name(image, target))
            .collect();
        Self { results: super::results::by_name(image, classes), constructors }
    }

    /// The object that `value`, a whole call, gives.
    pub fn value(&self, value: &str, classes: &Classes) -> Option<Value> {
        self.made(value, classes)
            .map(Value::Made)
            .or_else(|| super::results::call_result(value, &self.results).map(Value::Object))
    }

    /// The class of the object that `value`, `Create(CLASS, 1, ...)`, makes, by VMT.
    fn made(&self, value: &str, classes: &Classes) -> Option<u64> {
        let (callee, rest) = value.split_once('(')?;
        let mut arguments = rest.strip_suffix(')')?.split([',', ')']).map(str::trim);
        let vmt = arguments.next().and_then(super::c_names::parse_offset)?;
        let makes = arguments.next() == Some("1") && self.constructors.contains(callee.trim_start_matches('$'));
        // One call that ends the expression, not `Create(A, 1) + f(b)`.
        (makes && super::results::is_whole_call(value)).then(|| classes.at(vmt).map(|class| class.vmt))?
    }
}
