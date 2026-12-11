/*
 * XRef — pointers into pinned managed arrays (`fixed (byte* p = &a[0])`) in the IL evaluator (#413)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A protector's runtime pins a byte array and walks it with a pointer: `ldelema byte; conv.u`,
//! then `add`, `ldind.u4`, `stind.i1`. The evaluator keeps such a pointer as the element address
//! it is (`Value::ElemAddr`): arithmetic moves the index by whole elements, and a load or store
//! wider or narrower than an element reads or writes the bytes of a byte array, little-endian.

// Loads and stores reinterpret bytes as `ldind` and `stind` do: the truncations are the IL's.
#![allow(clippy::cast_possible_wrap, clippy::cast_sign_loss, clippy::cast_possible_truncation)]

use super::eval::Machine;
use super::fold::Const;
use super::runtime::{Elem, Value};

/// Bytes an `ldind.*` / `stind.*` opcode reads or writes; `None` for one with an object operand.
pub fn width(name: &str) -> Option<usize> {
    let suffix = name.rsplit('.').next()?;
    Some(match suffix {
        "i1" | "u1" => 1,
        "i2" | "u2" => 2,
        "i4" | "u4" | "r4" => 4,
        "i8" | "r8" | "i" => 8,
        _ => return None,
    })
}

impl Machine<'_, '_> {
    /// `add` or `sub` of a pinned-array pointer and an integer, or the distance of two pointers
    /// into one array; `None` when neither operand is such a pointer.
    pub(super) fn pinned_arith(&self, name: &str, left: &Value, right: &Value) -> Option<Value> {
        let size = |array: usize| self.arrays.get(array).map(|array| element_size(array.kind));
        let offset = |value: &Value| value.int().map(Const::wide);
        match (name, left, right) {
            ("add", Value::ElemAddr(array, index), other) | ("add", other, Value::ElemAddr(array, index)) => {
                let bytes = offset(other)?;
                let size = size(*array)? as i64;
                (bytes % size == 0).then_some(())?;
                let moved = i64::try_from(*index).ok()?.checked_add(bytes / size)?;
                Some(Value::ElemAddr(*array, usize::try_from(moved).ok()?))
            }
            ("sub", Value::ElemAddr(array, index), Value::ElemAddr(other, from)) if array == other => {
                let elements = i64::try_from(*index).ok()? - i64::try_from(*from).ok()?;
                Some(Value::Int(Const::I64(elements * size(*array)? as i64)))
            }
            ("sub", Value::ElemAddr(array, index), other) => {
                let bytes = offset(other)?;
                let size = size(*array)? as i64;
                (bytes % size == 0).then_some(())?;
                let moved = i64::try_from(*index).ok()?.checked_sub(bytes / size)?;
                Some(Value::ElemAddr(*array, usize::try_from(moved).ok()?))
            }
            _ => None,
        }
    }

    /// `ldind.*` of `width` bytes through a pinned byte-array pointer whose elements are narrower;
    /// `None` when the address is no such pointer (the caller then reads the element itself).
    pub(super) fn pinned_load(&self, address: &Value, name: &str) -> Option<Value> {
        let Value::ElemAddr(array, index) = address else { return None };
        let array = self.arrays.get(*array)?;
        let count = width(name)?;
        if element_size(array.kind) != 1 || count == 1 {
            return None;
        }
        let mut bytes = [0_u8; 8];
        for (offset, byte) in bytes.iter_mut().take(count).enumerate() {
            *byte = array.items.get(index + offset)?.int()?.wide() as u8;
        }
        let raw = u64::from_le_bytes(bytes);
        Some(Value::Int(match name.rsplit('.').next()? {
            "i2" => Const::I32(i32::from(raw as u16 as i16)),
            "u2" => Const::I32(i32::from(raw as u16)),
            "i4" | "u4" | "r4" => Const::I32(raw as u32 as i32),
            _ => Const::I64(raw as i64),
        }))
    }

    /// `stind.*` of `width` bytes through a pinned byte-array pointer whose elements are narrower;
    /// `None` when the address is no such pointer.
    pub(super) fn pinned_store(&mut self, address: &Value, name: &str, value: &Value) -> Option<()> {
        let Value::ElemAddr(array, index) = address else { return None };
        let count = width(name)?;
        let array = self.arrays.get_mut(*array)?;
        if element_size(array.kind) != 1 || count == 1 {
            return None;
        }
        let bytes = value.int()?.wide().to_le_bytes();
        for (offset, byte) in bytes.iter().take(count).enumerate() {
            *array.items.get_mut(index + offset)? = Value::Int(Const::I32(i32::from(*byte)));
        }
        Some(())
    }
}

const fn element_size(kind: Elem) -> usize {
    match kind {
        Elem::I1 | Elem::U1 => 1,
        Elem::I2 | Elem::U2 => 2,
        Elem::I4 => 4,
        Elem::I8 | Elem::Ref => 8,
    }
}

#[cfg(test)]
mod tests {
    use super::width;

    #[test]
    fn indirect_widths_by_opcode() {
        assert_eq!(width("ldind.u1"), Some(1));
        assert_eq!(width("stind.i2"), Some(2));
        assert_eq!(width("ldind.u4"), Some(4));
        assert_eq!(width("ldind.i"), Some(8));
        assert_eq!(width("ldind.ref"), None);
        assert_eq!(width("ldobj"), None);
    }
}
