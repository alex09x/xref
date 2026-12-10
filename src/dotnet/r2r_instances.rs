/*
 * XRef — ReadyToRun instance entry points: the generic instantiations compiled to native code (#343)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Generic methods, and methods of generic types, are compiled per instantiation (shared ones use
//! `__Canon` for reference types). `InstanceMethodEntryPoints` is a native-format hashtable: a
//! header byte (bucket count and index width), bucket offsets, then per bucket entries of a hash
//! byte and a relative offset. Each entry is a `ReadyToRun` method signature (flags, owner type,
//! method token, type arguments) followed by the same entry-point data as a `MethodDef`'s.

use super::r2r::{Instance, Reader};
use super::signature::{self, Reader as SigReader};

/// `READYTORUN_METHOD_SIG_*` flags.
const MODULE_OVERRIDE: u32 = 0x80;
const OWNER_TYPE: u32 = 0x40;
const CONSTRAINED: u32 = 0x20;
const MEMBER_REF_TOKEN: u32 = 0x10;
const SLOT_INSTEAD_OF_TOKEN: u32 = 0x08;
const METHOD_INSTANTIATION: u32 = 0x04;

/// The most entries read: a damaged table ends there.
const MAX_ENTRIES: usize = 1 << 20;

/// A `ReadyToRun` method signature.
pub struct MethodSig {
    pub owner: Option<String>,
    /// A `MethodDef` or `MemberRef` token, 0 when the method is named by a slot.
    pub token: u32,
    pub args: Vec<String>,
}

/// Read a `ReadyToRun` method signature.
pub fn method_sig<F: Fn(u32) -> String>(sig: &mut SigReader<'_, F>) -> Option<MethodSig> {
    let flags = sig.compressed()?;
    if flags & MODULE_OVERRIDE != 0 {
        sig.compressed()?;
    }
    let owner = if flags & OWNER_TYPE != 0 { Some(sig.read_type()?) } else { None };
    let token = if flags & SLOT_INSTEAD_OF_TOKEN != 0 {
        sig.compressed()?;
        0
    } else {
        let table: u32 = if flags & MEMBER_REF_TOKEN != 0 { 0x0a } else { 0x06 };
        (table << 24) | sig.compressed()?
    };
    let args = if flags & METHOD_INSTANTIATION != 0 {
        let count = sig.compressed()?;
        (0..count).map(|_| sig.read_type()).collect::<Option<Vec<_>>>()?
    } else {
        Vec::new()
    };
    if flags & CONSTRAINED != 0 {
        sig.read_type()?;
    }
    Some(MethodSig { owner, token, args })
}

/// Every instance entry of the hashtable at `table`.
pub fn read(reader: &Reader<'_>, table: u32) -> Vec<Instance> {
    let mut found = Vec::new();
    let Some(header) = reader.byte(table) else { return found };
    let base = table + 1;
    let shift = header >> 2;
    if shift > 24 {
        return found;
    }
    let width = 1_u32 << (header & 3);
    let offset_at =
        |at: u32| -> Option<u32> { (0..width).try_fold(0, |value, i| Some(value | (reader.byte(at + i)? << (8 * i)))) };
    for bucket in 0..1_u32 << shift {
        let (Some(start), Some(end)) = (offset_at(base + width * bucket), offset_at(base + width * (bucket + 1)))
        else {
            break;
        };
        let (mut at, end) = (base + start, base + end);
        while at < end && found.len() < MAX_ENTRIES {
            // The low byte of the hash, then the entry's offset relative to here.
            at += 1;
            let Some((delta, next)) = reader.signed(at) else { return found };
            let entry = at.wrapping_add_signed(delta);
            at = next;
            if let Some(instance) = instance(reader, entry) {
                found.push(instance);
            }
        }
    }
    found
}

/// The signature and function index of the entry at `entry`.
fn instance(reader: &Reader<'_>, entry: u32) -> Option<Instance> {
    let bytes = reader.rest(entry)?;
    let mut sig = SigReader::new(bytes, signature::unnamed as fn(u32) -> String);
    method_sig(&mut sig)?;
    let length = sig.offset();
    let (id, _) = reader.unsigned(entry + u32::try_from(length).ok()?)?;
    let function = if id & 1 != 0 { id >> 2 } else { id >> 1 };
    Some(Instance { sig: bytes[..length].to_vec(), function: function as usize })
}
