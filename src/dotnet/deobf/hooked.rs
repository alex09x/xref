/*
 * XRef — the table a JIT compileMethod hook swaps method bodies in from (#413)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A protector that hooks the JIT's `compileMethod` leaves the stubs in the image and keeps, in a
//! static `Hashtable`, an entry for each protected method under the address (as a `long`) of its
//! stub's IL code: an object with a pointer field, where its real IL is in memory the initializer
//! allocated, and an int field, its size. The hook replaces `CORINFO_METHOD_INFO.ILCode` and
//! `ILCodeSize` with them; the method's header, its locals and max stack, stays. After the
//! initializer's run, `hook_table` reads each entry's code back from the evaluator's memory.

use super::bodies::POINTERS;
use super::eval::Machine;
use super::runtime::Value;
use crate::dotnet::tables::row_of;

/// The largest body one entry gives.
const LARGEST: usize = 1 << 20;

impl Machine<'_, '_> {
    /// The entries of the hook tables static fields hold: the address of each stub's IL code
    /// and the code the entry points at.
    pub(super) fn hook_table(&self) -> Vec<(u64, Vec<u8>)> {
        let mut found = Vec::new();
        let mut tables: Vec<usize> = self
            .statics
            .values()
            .filter_map(|value| if let Value::Hashtable(index) = value { Some(*index) } else { None })
            .collect();
        tables.sort_unstable();
        tables.dedup();
        for table in tables {
            let Some(entries) = self.hashtables.get(table) else { continue };
            for (key, value) in entries {
                let Some(address) = key.int().map(|key| key.wide().cast_unsigned()) else { continue };
                if let Some(code) = self.entry_code(value) {
                    found.push((address, code));
                }
            }
        }
        found
    }

    /// The code an entry object points at: its one pointer-sized field and its one int field.
    fn entry_code(&self, entry: &Value) -> Option<Vec<u8>> {
        let Value::Object(object) = entry else { return None };
        let assembly = self.analysis.assembly;
        let (_, fields) = self.objects.get(*object)?;
        let (mut pointer, mut size) = (None, None);
        for (&field, value) in fields {
            let def = assembly.fields.get(row_of(field).checked_sub(1)? as usize)?;
            let ty = assembly.field_type(def);
            let slot = if POINTERS.contains(&ty.as_str()) {
                &mut pointer
            } else if matches!(ty.as_str(), "int" | "uint") {
                &mut size
            } else {
                continue;
            };
            if slot.replace(value.clone()).is_some() {
                // Two of a kind: not an entry of this shape.
                return None;
            }
        }
        let count = size?.index().filter(|&count| count > 0 && count <= LARGEST)?;
        self.memory.as_ref()?.read(&pointer?, count)
    }
}
