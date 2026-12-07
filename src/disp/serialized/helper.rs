/*
 * XRef — `disp --who-serializes`: the key a small field helper writes with its argument
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A field passed to a call without a key: the helper it calls may pass the key with it, write
//! the key and then pass the field to the next call, or write the key and then the value itself.

use iced_x86::{FlowControl, Instruction, OpKind, Register};

use super::{copied_from, is_call, key_literal, overwrites, written};
use crate::expr::ABI_ARGS;
use crate::image::Image;
use crate::listing::describe_branch;
use crate::scan::decode;

/// Largest helper looked into: a field helper only forwards its argument with a key.
const MAX_HELPER_BYTES: u64 = 0x200;

/// Calls followed inside a helper before giving up.
const MAX_HELPER_CALLS: usize = 4;

/// Whether `instruction` uses one of `holders` other than by copying it or writing over it.
fn reads_held(instruction: &Instruction, holders: &[Register]) -> bool {
    if copied_from(instruction).is_some() {
        return false;
    }
    let held = |register: Register| register != Register::None && holders.contains(&register.full_register());
    let memory = (0..instruction.op_count()).any(|index| instruction.op_kind(index) == OpKind::Memory);
    (memory && (held(instruction.memory_base()) || held(instruction.memory_index())))
        || (0..instruction.op_count()).any(|index| {
            instruction.op_kind(index) == OpKind::Register
                && held(instruction.op_register(index))
                && (index > 0 || !overwrites(instruction))
        })
}

/// The key a small helper called by `call` passes together with its argument `register`
/// (unchanged or copied to another register), and the call it passes them to.
pub(super) fn helper_key(image: &Image, call: &Instruction, register: Register) -> Option<(String, String)> {
    let target = match call.op0_kind() {
        OpKind::NearBranch64 | OpKind::NearBranch32 => call.near_branch_target(),
        _ => return None,
    };
    let helper = image.function_at(target).filter(|f| f.start == target && f.end - f.start <= MAX_HELPER_BYTES)?;
    let code = image.code(&helper)?;
    let mut listing = Vec::new();
    decode(code, helper.start, |instruction| listing.push(*instruction));
    let mut holders = vec![register];
    let mut key: Option<String> = None;
    // A key written by a call of its own; the value goes to the very next call (`serialize_key`,
    // then the value). A later call (a drop, a panic path) says nothing about the key.
    let mut written_key: Option<String> = None;
    // The key the helper's first call writes before the field is used, with the field kept past
    // that call: a field serializer that writes the value itself, as a unit enum's variant name
    // chosen by comparing the field. It answers when no call takes the field after a key.
    let mut first_key: Option<(String, String)> = None;
    let mut used = false;
    let mut calls = 0;
    for instruction in &listing {
        if matches!(instruction.flow_control(), FlowControl::Return | FlowControl::IndirectBranch) {
            return first_key;
        }
        if is_call(instruction, &helper) {
            let passes_field = holders.iter().any(|held| ABI_ARGS.contains(held));
            let kept = holders.iter().any(|held| !ABI_ARGS.contains(held) && *held != Register::RAX);
            if calls == 0
                && !used
                && !passes_field
                && kept
                && let Some(name) = &key
            {
                first_key = Some((name.clone(), describe_branch(image, instruction)));
            }
            match key.take() {
                Some(name) if passes_field => return Some((name, describe_branch(image, instruction))),
                Some(name) => written_key = Some(name),
                None if passes_field => {
                    return written_key.map(|name| (name, describe_branch(image, instruction))).or(first_key);
                }
                None => written_key = None,
            }
            calls += 1;
            if calls >= MAX_HELPER_CALLS {
                return first_key;
            }
            holders.retain(|held| !ABI_ARGS.contains(held) && *held != Register::RAX);
            continue;
        }
        if let Some(text) = key_literal(image, &listing, instruction) {
            key = Some(text);
            holders.retain(|held| Some(*held) != written(instruction));
            continue;
        }
        used |= reads_held(instruction, &holders);
        let copied = copied_from(instruction).is_some_and(|source| holders.contains(&source));
        if let Some(written) = written(instruction) {
            holders.retain(|held| *held != written);
            if copied {
                holders.push(written);
            }
        }
    }
    first_key
}
