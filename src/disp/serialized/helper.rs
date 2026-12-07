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
//! A serializer for the `MessagePack` format writes a short key into its buffer with byte stores,
//! no literal.

use iced_x86::{Code, FlowControl, Instruction, OpKind, Register};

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

/// Shown in place of the call writing the key when the helper stores the key's bytes itself.
const INLINE: &str = "key written inline";

/// The `MessagePack` `fixstr` key that `stored` (immediate bytes the helper wrote, in code order)
/// ends with: a header `0xa0 | n` and `n` identifier characters.
fn inline_key(stored: &[u8]) -> Option<String> {
    (1..=0x1f).find_map(|n: usize| {
        let at = stored.len().checked_sub(n + 1)?;
        let text = &stored[at + 1..];
        let identifier = text.iter().all(|&c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'.' | b'-'));
        (usize::from(stored[at]) == 0xa0 + n && identifier).then(|| String::from_utf8_lossy(text).into_owned())
    })
}

/// The key a small helper called by `call` passes together with its argument `register`
/// (unchanged or copied to another register), and the call it passes them to. With
/// `own_key`, also a key the helper writes before it uses the field: weaker evidence, left out
/// when the field follows a key-only call, whose key is then the field's.
pub(super) fn helper_key(
    image: &Image,
    call: &Instruction,
    register: Register,
    own_key: bool,
) -> Option<(String, String)> {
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
    // chosen by comparing the field. It answers when no call takes the field after a key. A name
    // starting with a capital is a type's (`serialize_struct("Inner", n)`), not a key.
    let mut first_key: Option<(String, String)> = None;
    let mut used = false;
    // Bytes stored as immediates before the first call and the first use of the field.
    let mut stored: Vec<u8> = Vec::new();
    let mut calls = 0;
    for instruction in &listing {
        if matches!(instruction.flow_control(), FlowControl::Return | FlowControl::IndirectBranch) {
            return first_key;
        }
        if is_call(instruction, &helper) {
            let passes_field = holders.iter().any(|held| ABI_ARGS.contains(held));
            let kept = holders.iter().any(|held| !ABI_ARGS.contains(held) && *held != Register::RAX);
            if own_key
                && calls == 0
                && !used
                && !passes_field
                && kept
                && let Some(name) = &key
                && !name.starts_with(|c: char| c.is_ascii_uppercase())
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
        if !used && reads_held(instruction, &holders) {
            used = true;
            if own_key && calls == 0 {
                first_key = inline_key(&stored).map(|name| (name, INLINE.to_owned()));
            }
        }
        if !used && instruction.code() == Code::Mov_rm8_imm8 && instruction.op0_kind() == OpKind::Memory {
            stored.push(instruction.immediate8());
        }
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
