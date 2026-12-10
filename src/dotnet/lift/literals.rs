/*
 * XRef — constants typed by where they go in pseudo-C#: bool literals and enum members (#400)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! IL loads `true` as `ldc.i4.1` and `ConsoleColor.Green` as `ldc.i4.s 10`. A constant that goes
//! to a parameter, a field, a local or the return value of type `bool` reads as `true` or `false`,
//! and one of an enum type as the member with that value (`crate::dotnet::enums`).

use super::super::signature::Reader;
use super::super::tables::{FIELD, MEMBER_REF, row_of, table_of};
use super::Lifter;
use super::ops::short_type;

impl Lifter<'_> {
    /// `value` as a constant of type `ty` reads: unchanged unless it is an integer literal and
    /// `ty` is `bool` or an enum.
    pub(super) fn typed(&self, ty: &str, value: String) -> String {
        let Ok(number) = value.parse::<i64>() else { return value };
        if ty == "bool" {
            return match number {
                0 => "false".to_owned(),
                1 => "true".to_owned(),
                _ => value,
            };
        }
        self.deobf
            .enum_members(ty)
            .map_or(value, |members| crate::dotnet::enums::member_text(short_type(ty), &members, number))
    }

    /// `value` stored to the field `token`, typed by the field's type.
    pub(super) fn field_typed(&self, token: u32, value: String) -> String {
        match self.field_type_of(token) {
            Some(ty) => self.typed(&ty, value),
            None => value,
        }
    }

    /// The type of the field `token`: a field of this assembly or one a member reference names.
    pub(super) fn field_type_of(&self, token: u32) -> Option<String> {
        let assembly = self.assembly;
        match table_of(token) {
            FIELD => {
                assembly.fields.get(row_of(token).wrapping_sub(1) as usize).map(|field| assembly.field_type(field))
            }
            MEMBER_REF => {
                let blob = assembly.md.heaps.blob(assembly.md.tables.get(MEMBER_REF, row_of(token), 2));
                // A field signature starts with 0x06; a method's does not.
                (blob.first() == Some(&0x06))
                    .then(|| Reader::new(blob, |inner| assembly.type_name(inner)).field())
                    .flatten()
            }
            _ => None,
        }
    }

    /// The type of argument `index` of the method being lifted (`this` is argument 0 of an
    /// instance method).
    pub(super) fn arg_type(&self, index: usize) -> Option<String> {
        let sig = self.assembly.method_sig(self.current)?;
        let index = if sig.has_this { index.checked_sub(1)? } else { index };
        sig.params.get(index).cloned()
    }

    /// `value` stored to local `slot`, typed by the local's type.
    pub(super) fn local_typed(&self, slot: usize, value: String) -> String {
        match self.names.local_types.get(slot) {
            Some(ty) => self.typed(ty, value),
            None => value,
        }
    }

    /// The return type of the method being lifted.
    pub(super) fn return_type(&self) -> Option<String> {
        self.assembly.method_sig(self.current).map(|sig| sig.ret)
    }
}
