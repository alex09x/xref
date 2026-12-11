/*
 * XRef — static fields a static constructor computes, read by evaluating it once (#414)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A string key spelled `K ^ Holder.Field` folds only when `Field` is a constant. The symbolic
//! walk reads a field a static constructor stores a literal into; one it computes through locals
//! or helpers is read here by running that constructor once in the bounded evaluator (never the
//! CLR), per type, and taking the integers it left. A constructor the evaluator cannot finish (a
//! call it does not model, a loop past its step budget) leaves its fields unknown, with the reason.

use std::collections::{BTreeMap, HashMap};

use super::Analysis;
use super::eval::{Machine, STEPS};
use super::fold::Const;
use super::runtime::Value;
use crate::dotnet::il::Operand;
use crate::dotnet::tables::row_of;

/// Why a static field a key reads stays unknown.
pub type Unresolved = HashMap<u32, &'static str>;

/// What evaluating static constructors gave: the fields it computed and those it could not.
pub struct Statics {
    pub constants: HashMap<u32, Const>,
    pub unresolved: Unresolved,
}

/// The integer static fields the code reads that only their type's static constructor stores
/// and the walk did not fold, read by running each such constructor once.
pub fn evaluate(analysis: &Analysis) -> Statics {
    let assembly = analysis.assembly;
    // The fields to read, by the static constructor storing them.
    let mut wanted: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    for code in &analysis.code {
        for instruction in code {
            let ("ldsfld", Operand::Token(field)) = (instruction.name, &instruction.operand) else { continue };
            if analysis.constants.contains_key(field) || analysis.delegates.contains_key(field) {
                continue;
            }
            let Some(home) = analysis.home(*field) else { continue };
            let owner = assembly.fields.get(row_of(*field).wrapping_sub(1) as usize).map(|f| f.owner);
            let own = assembly.methods.get(home.wrapping_sub(1) as usize).map(|m| m.owner);
            // Only a type's own static constructor: the module initializer is the run-time pass's.
            if owner.is_none() || owner != own {
                continue;
            }
            let fields = wanted.entry(home).or_default();
            if !fields.contains(field) {
                fields.push(*field);
            }
        }
    }
    let mut constants = HashMap::new();
    let mut unresolved = HashMap::new();
    for (cctor, fields) in wanted {
        let mut machine = Machine::new(analysis);
        machine.ran.insert(cctor);
        let finished = machine.invoke((0x06 << 24) | cctor, Vec::new()).is_some();
        for field in fields {
            match machine.statics.get(&field) {
                Some(Value::Int(value)) if finished => {
                    constants.insert(field, *value);
                }
                _ if finished => {}
                _ => {
                    let reason = if machine.steps > STEPS {
                        "its static constructor runs past the step budget"
                    } else {
                        "its static constructor does what the evaluator does not model"
                    };
                    unresolved.insert(field, reason);
                }
            }
        }
    }
    Statics { constants, unresolved }
}

impl Analysis<'_> {
    /// The unresolved static field the key of the decryptor call at `offset` in `MethodDef` row
    /// `row` reads: the `ldsfld` among the constants and arithmetic just before the call.
    pub(super) fn blocking_field(&self, row: u32, offset: u32) -> Option<u32> {
        let code = self.code(row);
        let at = code.iter().position(|instruction| instruction.offset == offset)?;
        for instruction in code[..at].iter().rev() {
            match (instruction.name, &instruction.operand) {
                ("ldsfld", Operand::Token(field)) if self.unresolved.contains_key(field) => return Some(*field),
                ("ldsfld" | "nop", _) => {}
                (name, _) if super::walk::ldc(instruction).is_some() || super::fold::arity(name).is_some() => {}
                _ => return None,
            }
        }
        None
    }
}
