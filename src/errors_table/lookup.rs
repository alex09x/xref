/*
 * XRef — Data-table form of `errors`: pointer/length pairs indexed by the discriminant
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! When every arm of a `Display` only writes a plain string, LLVM turns the `match` into two
//! lookup tables indexed by the discriminant: the string addresses (32-bit offsets from the table
//! in position-independent code, `movsxd r, [rT+rI*4]`, or absolute 64-bit pointers) and their
//! lengths (`mov r, [rL+rI*8]`). This module reads such pairs back as rows.

use std::collections::HashMap;
use std::ops::Range;

use iced_x86::{Instruction, Mnemonic, OpKind, Register};

use super::{Enum, Form, Row, template::escape};
use crate::image::{Image, Slot};

/// Rows read from one data table at most.
const MAX_ROWS: u64 = 4096;
/// Longest message a length entry may give.
const MAX_LEN: u64 = 4096;

/// A table load: its base, its entry size (4 for offsets, 8 for pointers or lengths) and the
/// register indexing it.
#[derive(Clone, Copy)]
struct Load {
    base: u64,
    size: u64,
    index: Register,
}

/// The table loads of `listing`: `lea rT, [rip+T]` followed by an indexed load from `rT` (plus
/// its displacement), or an indexed load from an absolute displacement. Only a 4-byte read with
/// `movsxd` or an 8-byte read with `mov` counts.
fn loads(listing: &[Instruction]) -> Vec<Load> {
    let mut leas: HashMap<Register, u64> = HashMap::new();
    let mut out = Vec::new();
    for i in listing {
        if i.mnemonic() == Mnemonic::Lea && i.is_ip_rel_memory_operand() {
            leas.insert(i.op0_register().full_register(), i.ip_rel_memory_address());
            continue;
        }
        let read = i.memory_size().size();
        let size = match (i.mnemonic(), i.memory_index_scale()) {
            (Mnemonic::Movsxd, 4) if read == 4 => 4,
            (Mnemonic::Mov, 8) if read == 8 && i.op0_kind() == OpKind::Register && i.op1_kind() == OpKind::Memory => 8,
            _ => {
                if i.op_count() > 0 && i.op0_kind() == OpKind::Register {
                    leas.remove(&i.op0_register().full_register());
                }
                continue;
            }
        };
        let base = match i.memory_base() {
            Register::None => Some(i.memory_displacement64()),
            register => leas.get(&register.full_register()).map(|&lea| lea.wrapping_add(i.memory_displacement64())),
        };
        if let Some(base) = base {
            out.push(Load { base, size, index: i.memory_index().full_register() });
        }
        leas.remove(&i.op0_register().full_register());
    }
    out
}

/// The address entry `index` of a pointer table names, when it is data outside code.
fn pointer(image: &Image, table: Load, index: u64) -> Option<u64> {
    let at = table.base.checked_add(index.checked_mul(table.size)?)?;
    let target = if table.size == 4 {
        let offset = i32::from_le_bytes(image.read(at, 4)?.try_into().ok()?);
        table.base.checked_add_signed(i64::from(offset))?
    } else {
        // A position-independent binary may keep the address in the slot's relocation only.
        match image.slot(at) {
            Some(Slot::Pointer(target)) => target,
            Some(Slot::Import(_)) => return None,
            None => image.read_u64(at)?,
        }
    };
    image.function_at(target).is_none().then_some(target)
}

/// Entry `index` of a length table, when it is a plausible message length. A zero ends the
/// table: the room up to the other table includes alignment padding, which reads as zeros, so
/// it cannot tell an empty message from the end.
fn length(image: &Image, table: Load, index: u64) -> Option<usize> {
    let value = image.read_u64(table.base.checked_add(index.checked_mul(8)?)?)?;
    (1..=MAX_LEN).contains(&value).then(|| usize::try_from(value).ok()).flatten()
}

/// The pointer table `pointers` read with the length table `lengths`: rows while both entries
/// give UTF-8 text (newlines and tabs allowed, as in templates), never into the other table.
fn read(image: &Image, pointers: Load, lengths: Load) -> Vec<Row> {
    let room = |from: u64, other: u64, size: u64| if other > from { (other - from) / size } else { MAX_ROWS };
    let limit =
        room(pointers.base, lengths.base, pointers.size).min(room(lengths.base, pointers.base, 8)).min(MAX_ROWS);
    (0..limit)
        .map_while(|index| {
            let (at, len) = (pointer(image, pointers, index)?, length(image, lengths, index)?);
            let text = std::str::from_utf8(image.read(at, len)?).ok()?;
            if text.chars().any(|c| c.is_control() && c != '\n' && c != '\t') {
                return None;
            }
            Some(Row { index: usize::try_from(index).ok()?, template: Some(escape(text)), placeholders: 0 })
        })
        .collect()
}

/// The data tables of `function` (decoded as `listing`): a pointer table paired with the first
/// length table indexed by the same register that reads at least two rows with it.
pub fn data_tables(image: &Image, function: &Range<u64>, listing: &[Instruction]) -> Vec<Enum> {
    let found = loads(listing);
    let mut out: Vec<Enum> = Vec::new();
    for &pointers in &found {
        if pointer(image, pointers, 0).is_none()
            || (pointers.size == 8 && length(image, pointers, 0).is_some())
            || out.iter().any(|e| e.table == pointers.base)
        {
            continue;
        }
        let rows = found
            .iter()
            .filter(|l| l.size == 8 && l.base != pointers.base && l.index == pointers.index)
            .map(|&lengths| read(image, pointers, lengths))
            .find(|rows| rows.len() >= 2);
        if let Some(rows) = rows {
            out.push(Enum {
                function: function.clone(),
                table: pointers.base,
                form: Form::DataTable,
                rows,
                dropped: 0,
            });
        }
    }
    out
}
