/*
 * XRef — value types (structs and explicit-layout unions) inside the IL evaluator
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A struct of the assembly is an object on the evaluator's heap that is copied whenever it is
//! read by value, so a store through one copy never shows in another. A struct with an explicit
//! layout keeps its bytes instead of its fields: an obfuscator's virtual machine keeps a number
//! in a union of `byte`, `short`, `int` and the rest at offset 0, and reads it back through a
//! field of another width or sign.

// The fields are read and written in their IL widths: the casts keep them.
#![allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_possible_wrap)]

use std::collections::HashMap;

use super::eval::Machine;
use super::fold::Const;
use super::runtime::Value;
use super::tokens::TokenMap;
use crate::dotnet::tables::{FIELD, row_of, table_of};

/// The `FieldLayout` table: an offset and a field row.
const FIELD_LAYOUT: usize = 0x10;

/// How the evaluator keeps the instances of a type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A class: one object, shared by every reference.
    Class,
    /// A struct: copied when read by value.
    Struct,
    /// A struct with an explicit layout, kept as its bytes.
    Explicit,
}

/// The width and signedness of a primitive field type.
fn primitive(ty: &str) -> Option<(usize, bool)> {
    Some(match ty {
        "bool" | "byte" => (1, false),
        "sbyte" => (1, true),
        "char" | "ushort" => (2, false),
        "short" => (2, true),
        "uint" => (4, false),
        "int" => (4, true),
        "ulong" => (8, false),
        "long" => (8, true),
        _ => return None,
    })
}

impl Machine<'_, '_> {
    /// How the instances of the `TypeDef` row `row` are kept.
    pub(super) fn kind(&mut self, row: u32) -> Kind {
        if let Some(&kind) = self.kinds.get(&row) {
            return kind;
        }
        let assembly = self.analysis.assembly;
        let kind = assembly.type_def(row).map_or(Kind::Class, |ty| {
            let value = ty.extends != 0 && assembly.type_name(ty.extends) == "System.ValueType";
            match (value, ty.flags & 0x18) {
                (false, _) => Kind::Class,
                (true, 0x10) => Kind::Explicit,
                (true, _) => Kind::Struct,
            }
        });
        self.kinds.insert(row, kind);
        kind
    }

    /// The struct type (`TypeDef` row) a field holds, when it holds one of the assembly's structs.
    pub(super) fn struct_field(&mut self, field: u32) -> Option<u32> {
        if let Some(&found) = self.struct_fields.get(&field) {
            return found;
        }
        let found = self.read_struct_field(field);
        self.struct_fields.insert(field, found);
        found
    }

    fn read_struct_field(&mut self, field: u32) -> Option<u32> {
        if table_of(field) != FIELD {
            return None;
        }
        let assembly = self.analysis.assembly;
        let def = assembly.fields.get(row_of(field).checked_sub(1)? as usize)?;
        let ty = assembly.field_type(def);
        let row = assembly.types.iter().position(|candidate| assembly.def_name(candidate) == ty)? as u32 + 1;
        (self.kind(row) != Kind::Class).then_some(row)
    }

    /// A new zeroed instance of the struct `row`.
    pub(super) fn new_struct(&mut self, row: u32) -> Option<Value> {
        self.allocate(1)?;
        let object = self.objects.len();
        self.objects.push((row, TokenMap::default()));
        if self.kind(row) == Kind::Explicit {
            let size = self.layout(row).iter().map(|(_, offset, width, _)| offset + width).max().unwrap_or(0);
            self.allocate(size)?;
            self.unions.insert(object, vec![0; size]);
        }
        Some(Value::Object(object))
    }

    /// `value` as a read by value gives it: a struct is copied, anything else stays.
    pub(super) fn by_value(&mut self, value: Value) -> Option<Value> {
        let Value::Object(object) = value else { return Some(value) };
        let row = self.objects.get(object)?.0;
        if self.kind(row) == Kind::Class {
            return Some(value);
        }
        self.allocate(1)?;
        let fields = self.objects.get(object)?.1.clone();
        let mut copied = TokenMap::default();
        copied.reserve(fields.len());
        for (field, inner) in fields {
            // A struct field inside a struct is a copy too.
            copied.insert(field, self.by_value(inner)?);
        }
        let copy = self.objects.len();
        self.objects.push((row, copied));
        if let Some(bytes) = self.unions.get(&object).cloned() {
            self.unions.insert(copy, bytes);
        }
        Some(Value::Object(copy))
    }

    /// The assembly's own struct named `name`, by its `TypeDef` row.
    pub(super) fn struct_named(&mut self, name: &str) -> Option<u32> {
        if let Some(found) = self.struct_names.get(name) {
            return *found;
        }
        let assembly = self.analysis.assembly;
        let row = assembly.types.iter().position(|ty| assembly.def_name(ty) == name).map(|at| at as u32 + 1);
        let found = row.filter(|&row| self.kind(row) != Kind::Class);
        self.struct_names.insert(name.to_owned(), found);
        found
    }

    /// The object `value` is or points at; a struct field, static or element that holds none yet
    /// gets a zeroed one.
    pub(super) fn object_at(&mut self, value: &Value) -> Option<usize> {
        match value {
            Value::Object(object) => Some(*object),
            Value::FieldAddr(..) | Value::StaticAddr(_) | Value::ElemAddr(..) => match self.deref(value)? {
                Value::Object(object) => Some(object),
                _ => None,
            },
            _ => None,
        }
    }

    /// Field `field` of `object`: the bytes of an explicit struct, a stored value, a zeroed struct
    /// for a struct field never written (stored, so later writes land in it), or zero.
    pub(super) fn field_value(&mut self, object: usize, field: u32) -> Option<Value> {
        if let Some(value) = self.union_load(object, field) {
            return Some(value);
        }
        if let Some(value) = self.objects.get(object)?.1.get(&field) {
            return Some(value.clone());
        }
        if let Some(row) = self.struct_field(field) {
            let value = self.new_struct(row)?;
            self.objects.get_mut(object)?.1.insert(field, value.clone());
            return Some(value);
        }
        self.zero(field)
    }

    /// Reset the struct `object` to zero (`initobj`).
    pub(super) fn clear(&mut self, object: usize) -> Option<()> {
        self.objects.get_mut(object)?.1.clear();
        if let Some(bytes) = self.unions.get_mut(&object) {
            bytes.fill(0);
        }
        Some(())
    }

    /// The fields of the explicit struct `row`: token, offset, width and signedness.
    fn layout(&mut self, row: u32) -> Vec<(u32, usize, usize, bool)> {
        if let Some(layout) = self.layouts.get(&row) {
            return layout.clone();
        }
        let layout = self.read_layout(row);
        self.layouts.insert(row, layout.clone());
        layout
    }

    fn read_layout(&self, row: u32) -> Vec<(u32, usize, usize, bool)> {
        let assembly = self.analysis.assembly;
        let t = &assembly.md.tables;
        let Some(ty) = assembly.type_def(row) else { return Vec::new() };
        let offsets: HashMap<u32, u32> =
            (1..=t.rows[FIELD_LAYOUT]).map(|at| (t.get(FIELD_LAYOUT, at, 1), t.get(FIELD_LAYOUT, at, 0))).collect();
        ty.fields
            .clone()
            .filter_map(|field| {
                let def = assembly.fields.get(field as usize - 1)?;
                if def.flags & 0x10 != 0 {
                    return None;
                }
                let (width, signed) = primitive(&assembly.field_type(def))?;
                Some(((u32::try_from(FIELD).ok()? << 24) | field, *offsets.get(&field)? as usize, width, signed))
            })
            .collect()
    }

    /// Read field `field` of the explicit struct `object`; `None` when it is not one.
    pub(super) fn union_load(&mut self, object: usize, field: u32) -> Option<Value> {
        self.unions.get(&object)?;
        let row = self.objects.get(object)?.0;
        let &(_, offset, width, signed) = self.layout(row).iter().find(|(token, ..)| *token == field)?;
        let bytes = self.unions.get(&object)?;
        let mut wide = [0_u8; 8];
        wide[..width].copy_from_slice(bytes.get(offset..offset + width)?);
        let raw = u64::from_le_bytes(wide);
        let shift = 64 - 8 * width as u32;
        let value = if signed { ((raw << shift) as i64) >> shift } else { raw as i64 };
        Some(Value::Int(if width == 8 { Const::I64(value) } else { Const::I32(value as i32) }))
    }

    /// Write field `field` of the explicit struct `object`; `None` when it is not one.
    pub(super) fn union_store(&mut self, object: usize, field: u32, value: &Value) -> Option<()> {
        let row = self.objects.get(object)?.0;
        let &(_, offset, width, _) = self.layout(row).iter().find(|(token, ..)| *token == field)?;
        let raw = value.int()?.wide().to_le_bytes();
        self.unions.get_mut(&object)?.get_mut(offset..offset + width)?.copy_from_slice(&raw[..width]);
        Some(())
    }
}
