/*
 * XRef — fields, addresses and zero values inside the IL evaluator
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! The evaluator's memory: the zero a field starts with, the fields of objects and of
//! explicit structs, the addresses `ldflda`, `ldsflda` and `ldelema` push, and `FieldInfo`.

use super::eval::Machine;
use super::runtime::{Elem, Value};
use crate::dotnet::tables::{FIELD, MEMBER_REF, row_of, table_of};

impl Machine<'_, '_> {
    /// The value a field of `token` starts with: zero or null by its type.
    pub(super) fn zero(&self, token: u32) -> Option<Value> {
        let assembly = self.analysis.assembly;
        if table_of(token) == MEMBER_REF && self.free {
            // A field of a generic type's instance: its type is in the `MemberRef` signature.
            let t = &assembly.md.tables;
            let blob = assembly.md.heaps.blob(t.get(MEMBER_REF, row_of(token), 2));
            let ty = crate::dotnet::signature::Reader::new(blob, |inner| assembly.type_name(inner)).field()?;
            return Some(Elem::of(&ty).zero());
        }
        if table_of(token) != FIELD {
            return None;
        }
        let field = assembly.fields.get(row_of(token).checked_sub(1)? as usize)?;
        Some(Elem::of(&assembly.field_type(field)).zero())
    }

    /// The value at the address `address`; any other value as it is.
    pub(super) fn deref(&mut self, address: &Value) -> Option<Value> {
        Some(match address {
            Value::FieldAddr(object, field) => self.field_value(*object, *field)?,
            Value::StaticAddr(field) => self.load_static(*field)?,
            Value::ElemAddr(array, index) => self.arrays.get(*array)?.items.get(*index)?.clone(),
            other => other.clone(),
        })
    }

    /// `FieldInfo.SetValue(target, value)`: a static field when the target is null.
    pub(super) fn set_field(&mut self, field: u32, target: &Value, value: Value) -> Option<()> {
        let field = self.own_member(field);
        match target {
            Value::Null => {
                self.statics.insert(field, value);
            }
            other => {
                let object = self.object_at(other)?;
                if self.union_store(object, field, &value).is_none() {
                    self.objects.get_mut(object)?.1.insert(field, value);
                }
            }
        }
        Some(())
    }

    /// `FieldInfo.GetValue(target)`.
    pub(super) fn get_field(&mut self, field: u32, target: &Value) -> Option<Value> {
        let field = self.own_member(field);
        match target {
            Value::Null => self.load_static(field),
            other => {
                let object = self.object_at(other)?;
                self.field_value(object, field)
            }
        }
    }

    /// Store `value` at the address `address`.
    pub(super) fn store_at(&mut self, address: &Value, value: Value) -> Option<()> {
        match address {
            Value::FieldAddr(object, field) => {
                if self.union_store(*object, *field, &value).is_none() {
                    self.objects.get_mut(*object)?.1.insert(*field, value);
                }
            }
            Value::StaticAddr(field) => {
                self.statics.insert(*field, value);
            }
            Value::ElemAddr(array, index) => {
                let array = self.arrays.get_mut(*array)?;
                let value = array.kind.store(value)?;
                *array.items.get_mut(*index)? = value;
            }
            _ => return None,
        }
        Some(())
    }

    /// The `TypeDef` row of the object `object`.
    pub(super) fn object_type(&self, object: usize) -> Option<u32> {
        self.objects.get(object).map(|(ty, _)| *ty)
    }
}
