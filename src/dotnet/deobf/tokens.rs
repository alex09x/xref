/*
 * XRef — the tokens the IL evaluator reads: what they name in this assembly, and maps keyed by them
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A `call` or a field access in a generic type names its member through a `MemberRef` or a
//! `MethodSpec`; the evaluator works on the method or field this assembly defines. Its maps are
//! keyed by tokens and rows, and a run reads them millions of times: they hash with one multiply.

use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasherDefault, Hasher};
use std::sync::OnceLock;

use super::Analysis;
use crate::dotnet::assembly::{Assembly, FieldDef, MethodDef};
use crate::dotnet::tables::{MEMBER_REF, METHOD_SPEC, TYPE_DEF, TYPE_SPEC, row_of, table_of};

/// A map and a set keyed by tokens, rows or indexes of the evaluator's own.
pub type TokenMap<K, V> = HashMap<K, V, BuildHasherDefault<TokenHasher>>;
pub type TokenSet<K> = HashSet<K, BuildHasherDefault<TokenHasher>>;

/// What each `MemberRef` names, by row - 1, once read.
pub type Owned = Vec<OnceLock<u32>>;

/// Hashes small integers by an odd multiply, which keeps their low bits apart.
#[derive(Clone, Copy, Debug, Default)]
pub struct TokenHasher(u64);

impl Hasher for TokenHasher {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.write_u64(byte.into());
        }
    }

    fn write_u32(&mut self, value: u32) {
        self.write_u64(value.into());
    }

    fn write_u64(&mut self, value: u64) {
        self.0 = (self.0.rotate_left(5) ^ value).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    }

    fn write_usize(&mut self, value: usize) {
        self.write_u64(value as u64);
    }
}

impl Analysis<'_> {
    /// The method a `MethodSpec` instantiates; any other token as it is. Type arguments are
    /// erased: the evaluator's values carry their own kinds.
    pub(super) fn generic_target(&self, token: u32) -> u32 {
        if table_of(token) == METHOD_SPEC {
            self.assembly.md.tables.coded(METHOD_SPEC, row_of(token), 0)
        } else {
            token
        }
    }

    /// The `MethodDef` or `Field` token a `MemberRef` names when its parent is one of the
    /// assembly's own types, generic instances included; any other token as it is. Each is
    /// read once.
    pub(super) fn own_member(&self, token: u32) -> u32 {
        if table_of(token) != MEMBER_REF {
            return token;
        }
        let known = self.owned.get(row_of(token).wrapping_sub(1) as usize);
        known.map_or(token, |known| *known.get_or_init(|| own_member(self.assembly, token)))
    }
}

/// The `MethodDef` or `Field` token the `MemberRef` `token` names; `token` itself for any other
/// token and when its parent is no type of `assembly`.
pub fn own_member(assembly: &Assembly, token: u32) -> u32 {
    if table_of(token) != MEMBER_REF {
        return token;
    }
    let t = &assembly.md.tables;
    let row = row_of(token);
    let parent = t.coded(MEMBER_REF, row, 0);
    let owner = match table_of(parent) {
        TYPE_DEF => row_of(parent),
        TYPE_SPEC => match generic_definition(assembly.md.heaps.blob(t.get(TYPE_SPEC, row_of(parent), 0))) {
            Some(owner) => owner,
            None => return token,
        },
        _ => return token,
    };
    let Some(ty) = assembly.type_def(owner) else { return token };
    let name = assembly.md.heaps.string(t.get(MEMBER_REF, row, 1));
    let blob = assembly.md.heaps.blob(t.get(MEMBER_REF, row, 2));
    // A field signature starts with 0x06; anything else is a method's.
    if blob.first() == Some(&0x06) {
        let fields: Vec<&FieldDef> = (ty.fields.clone())
            .filter_map(|field| assembly.fields.get(field as usize - 1))
            // A generated name replaced the one the reference still spells (#387).
            .filter(|def| def.name == name || assembly.obfuscated_name(def.token) == Some(name))
            .collect();
        // An obfuscator gives one name to fields of different types.
        let same = fields.iter().find(|def| assembly.md.heaps.blob(def.signature) == blob);
        return same.or_else(|| fields.first()).map_or(token, |def| def.token);
    }
    let overloads: Vec<&MethodDef> = (ty.methods.clone())
        .filter_map(|method| assembly.methods.get(method as usize - 1))
        .filter(|def| def.name == name || assembly.obfuscated_name(def.token) == Some(name))
        .collect();
    // A reference spells the signature of the definition, type parameters included; another
    // compiler may spell it differently, and then the number of parameters decides.
    let same = overloads.iter().find(|def| assembly.md.heaps.blob(def.signature) == blob);
    same.or_else(|| {
        let count = assembly.method_sig(token).map(|sig| sig.params.len());
        overloads.iter().find(|def| assembly.method_sig(def.token).map(|sig| sig.params.len()) == count)
    })
    .map_or(token, |def| def.token)
}

/// The `TypeDef` row a `TypeSpec` blob instantiates (`GENERICINST CLASS|VALUETYPE TypeDef ...`).
pub fn generic_definition(blob: &[u8]) -> Option<u32> {
    let [0x15, 0x11 | 0x12, rest @ ..] = blob else { return None };
    // A compressed `TypeDefOrRef` coded index: tag in the low two bits.
    let (value, _) = match *rest.first()? {
        byte if byte & 0x80 == 0 => (u32::from(byte), 1),
        byte if byte & 0xc0 == 0x80 => ((u32::from(byte & 0x3f) << 8) | u32::from(*rest.get(1)?), 2),
        byte => (
            (u32::from(byte & 0x1f) << 24)
                | (u32::from(*rest.get(1)?) << 16)
                | (u32::from(*rest.get(2)?) << 8)
                | u32::from(*rest.get(3)?),
            4,
        ),
    };
    (value.trailing_zeros() >= 2).then_some(value >> 2)
}
