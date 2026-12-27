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
use super::order::{Source, Value};
use crate::dotnet::enums::Members;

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

    /// The type that `source` gives.
    pub(super) fn type_from(&self, source: Source) -> Option<String> {
        match source {
            Source::Arg(index) => self.names.arg_types.get(index).cloned(),
            Source::Local(index) => self.names.local_types.get(index).cloned(),
            Source::Field(token) => self.field_type_of(token),
            Source::Call(token) => self.assembly.method_sig(token).map(|sig| sig.ret),
        }
    }

    /// The enum type `source` gives, with its members.
    fn enum_of(&self, source: Option<Source>) -> Option<(String, Members)> {
        let ty = self.type_from(source?)?;
        let members = self.deobf.enum_members(&ty)?;
        Some((ty, members))
    }

    /// The operands of `op` as text, a constant next to a value of an enum type as its member
    /// (`kind == Kind.Depth`, `flags & Flags.Hidden`) (#449).
    pub(super) fn named_constants(&self, op: &str, left: Value, right: Value) -> (String, String) {
        let bits = matches!(op, "&" | "|" | "^");
        if !bits && !matches!(op, "==" | "!=" | "<" | ">" | "<=" | ">=") {
            return (left.text, right.text);
        }
        let name = |of: &Value, constant: &Value| {
            let number: i64 = constant.text.parse().ok()?;
            let (ty, members) = self.enum_of(of.source)?;
            let text = crate::dotnet::enums::member_text(short_type(&ty), &members, number);
            // A mask that is no member stays a number.
            (!bits || !text.starts_with('(')).then_some(text)
        };
        let grouped = |text: String| if text.contains(" | ") { format!("({text})") } else { text };
        if let Some(text) = name(&left, &right) {
            return (left.text, grouped(text));
        }
        if let Some(text) = name(&right, &left) {
            return (grouped(text), right.text);
        }
        (left.text, right.text)
    }

    /// The member with value 0 of the enum `value` is of, which a branch on its truth tests.
    pub(super) fn enum_zero(&self, value: &Value) -> Option<String> {
        let (ty, members) = self.enum_of(value.source)?;
        members.iter().find(|(number, _)| *number == 0).map(|(_, name)| format!("{}.{name}", short_type(&ty)))
    }

    /// The text a `switch` on `value` with `cases` cases tests, and the number of the names its
    /// cases get when it is of an enum type (0: none). C# compiles a `switch` on an enum whose
    /// first case is not 0 as `value - first`.
    pub(super) fn switched(&mut self, value: Value, cases: usize) -> (String, u64) {
        let (text, source, first) = match value.minus {
            Some(minus) => (minus.0, Some(minus.1), minus.2),
            None => (value.text.clone(), value.source, 0),
        };
        let Some((ty, members)) = self.enum_of(source) else { return (value.text, 0) };
        let last = first.saturating_add(i64::try_from(cases).unwrap_or(i64::MAX));
        if !members.iter().any(|(member, _)| (first..last).contains(member)) {
            return (value.text, 0);
        }
        let names = CaseNames { ty: short_type(&ty).to_owned(), first, members };
        let known = self.switches.iter().position(|other| *other == names).unwrap_or_else(|| {
            self.switches.push(names);
            self.switches.len() - 1
        });
        (text, known as u64 + 1)
    }
}

/// How the cases of a `switch` on an enum read: case 0 is `first`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct CaseNames {
    ty: String,
    first: i64,
    members: Members,
}

impl CaseNames {
    pub fn of(&self, case: u64) -> String {
        let number = self.first.saturating_add(i64::try_from(case).unwrap_or(i64::MAX));
        crate::dotnet::enums::member_text(&self.ty, &self.members, number)
    }
}
