/*
 * XRef — constants held in the fields of a struct a static constructor fills once (#371)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Obfuscators hide keys in a static field of a struct type, often on the `<Module>` type, whose
//! fields its static constructor sets to constants (`ldsflda S; ldc K; stfld F`). Code reads them
//! as `ldsflda S; ldfld F`. A pair (S, F) holds its constant when that static constructor is the
//! only code storing F, it stores F of S once, nothing stores S as a whole, and every other use
//! of S's address only reads a field.

use std::collections::HashMap;

use super::Analysis;
use super::fold::Const;
use super::walk::{Known, Sym, walk};
use crate::dotnet::il::Operand;
use crate::dotnet::tables::row_of;

/// The (static field, instance field) pairs holding one constant.
pub fn struct_constants(analysis: &Analysis) -> HashMap<(u32, u32), Const> {
    let assembly = analysis.assembly;
    // Every `stfld` of a field, and every use of a static field's address other than a read.
    let mut stores: HashMap<u32, usize> = HashMap::new();
    let mut escapes: HashMap<u32, Vec<u32>> = HashMap::new();
    for (index, code) in analysis.code.iter().enumerate() {
        for (at, instruction) in code.iter().enumerate() {
            match (instruction.name, &instruction.operand) {
                ("stfld", Operand::Token(field)) => *stores.entry(*field).or_default() += 1,
                ("ldsflda", Operand::Token(field)) if code.get(at + 1).is_none_or(|next| next.name != "ldfld") => {
                    escapes.entry(*field).or_default().push(index as u32 + 1);
                }
                _ => {}
            }
        }
    }
    let empty_constants = HashMap::new();
    let empty_fields = HashMap::new();
    let known = Known { constants: &empty_constants, fields: &empty_fields };
    let mut found: HashMap<(u32, u32), Vec<Const>> = HashMap::new();
    for method in assembly.methods.iter().filter(|method| method.name == ".cctor") {
        let row = row_of(method.token);
        let mut candidates = Vec::new();
        walk(assembly, analysis.code(row), &known, |instruction, stack| {
            if let ("stfld", Operand::Token(field)) = (instruction.name, &instruction.operand)
                && let [.., Sym::Static(owner), Sym::Const(value)] = stack
            {
                candidates.push((*owner, *field, *value, instruction.offset));
            }
        });
        for (owner, field, value, offset) in candidates {
            // A store on one way only leaves the default on the others (#506).
            if !analysis.always(row, offset) {
                continue;
            }
            let Some(def) = assembly.fields.get(row_of(owner).wrapping_sub(1) as usize) else { continue };
            let only_here = escapes.get(&owner).is_none_or(|rows| rows.iter().all(|&r| r == row));
            if analysis.initializes(row, def.owner) && !analysis.stores.contains_key(&owner) && only_here {
                found.entry((owner, field)).or_default().push(value);
            }
        }
    }
    let mut per_field: HashMap<u32, usize> = HashMap::new();
    for (_, field) in found.keys() {
        *per_field.entry(*field).or_default() += 1;
    }
    found
        .into_iter()
        .filter(|((_, field), values)| values.len() == 1 && stores.get(field) == per_field.get(field))
        .map(|(key, values)| (key, values[0]))
        .collect()
}
