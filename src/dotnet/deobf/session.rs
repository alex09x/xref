/*
 * XRef — one run-time pass over an obfuscated assembly: its initializers, keys and strings
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Some obfuscators decrypt their strings with code xref cannot evaluate in isolation: the
//! decryptor's first call runs the obfuscator's own virtual machine over an encrypted resource,
//! after an integrity check of the file, and the keys its calls are spelled with
//! (`K ^ <Module>{GUID}.m_a.m_b`) are fields of an object a virtualized module initializer
//! builds. This pass runs all of that once, in one evaluator that keeps its heap between calls:
//! the module initializers first, whose objects give the keys, then every decryptor call whose
//! arguments fold with those keys. Nothing of the assembly is loaded or executed outside xref.

use std::collections::HashMap;

use super::Analysis;
use super::eval::Machine;
use super::fold::Const;
use super::walk::{Known, Sym, walk};
use crate::dotnet::il::Operand;

/// A decryptor call: the calling method's row, the call's offset, the decryptor and, when they
/// fold, its arguments.
pub struct Call {
    pub method: u32,
    pub offset: u32,
    pub callee: u32,
    pub args: Option<Vec<Const>>,
}

impl Analysis<'_> {
    /// The `TypeDef` rows of the `<Module>{GUID}` types an obfuscator adds, with a static
    /// constructor.
    fn module_types(&self) -> Vec<u32> {
        let assembly = self.assembly;
        (1..=assembly.types.len() as u32)
            .filter(|&row| {
                assembly.type_def(row).is_some_and(|ty| {
                    ty.name.starts_with("<Module>{")
                        && ty
                            .methods
                            .clone()
                            .any(|m| assembly.methods.get(m as usize - 1).is_some_and(|d| d.name == ".cctor"))
                })
            })
            .collect()
    }

    /// Every call of a string decryptor in the assembly, directly or through a stub taking its
    /// delegate last, with its arguments folded over `fields`.
    pub(super) fn decryptor_calls(&self, fields: &HashMap<(u32, u32), Const>) -> Vec<Call> {
        let known = Known { constants: &self.constants, fields };
        let mut found = Vec::new();
        for (index, code) in self.code.iter().enumerate() {
            let row = index as u32 + 1;
            let mut calls = Vec::new();
            walk(self.assembly, code, &known, |instruction, stack| {
                let ("call", Operand::Token(token)) = (instruction.name, &instruction.operand) else { return };
                if self.decryptor(*token) {
                    calls.push((instruction.offset, *token, stack.to_vec()));
                } else if self.dynamic.contains(token)
                    && let Some((target, _)) = self.forward_at(*token, row, instruction.offset)
                    && self.decryptor(target)
                {
                    // A decryptor reached through a stub: its arguments are all but the delegate.
                    calls.push((instruction.offset, target, stack[..stack.len().saturating_sub(1)].to_vec()));
                }
            });
            for (offset, callee, stack) in calls {
                let count = self.assembly.method_sig(callee).map_or(0, |sig| sig.params.len());
                let args = stack.len().checked_sub(count).and_then(|start| {
                    stack[start..]
                        .iter()
                        .map(|sym| if let Sym::Const(value) = sym { Some(*value) } else { None })
                        .collect()
                });
                found.push(Call { method: row, offset, callee, args });
            }
        }
        found
    }

    /// Run the module initializers and the decryptors in one evaluator when the bounded one cannot:
    /// the keys go into `fields`, the texts into the decryption cache.
    pub(super) fn run_time(&mut self) {
        let modules = self.module_types();
        let calls = self.decryptor_calls(&self.fields);
        // Without module initializers, the pass is needed only when a decryptor call that folds
        // does not evaluate on its own.
        let stuck =
            calls.iter().any(|call| call.args.as_ref().is_some_and(|args| self.decrypt(call.callee, args).is_none()));
        if modules.is_empty() && !stuck {
            return;
        }
        let (keys, texts) = {
            let mut machine = Machine::runtime(self);
            for &row in &modules {
                machine.run_initializer(row);
            }
            let keys = machine.object_keys();
            let mut fields = self.fields.clone();
            fields.extend(keys.iter().map(|(key, value)| (*key, *value)));
            let mut texts: HashMap<(u32, Vec<Const>), Option<String>> = HashMap::new();
            for call in self.decryptor_calls(&fields) {
                let Some(args) = call.args else { continue };
                if let std::collections::hash_map::Entry::Vacant(slot) = texts.entry((call.callee, args)) {
                    let text = machine.decrypt_kept(slot.key().0, &slot.key().1);
                    slot.insert(text);
                }
            }
            (keys, texts)
        };
        self.runtime_keys = keys.len();
        self.fields.extend(keys);
        self.cache.get_mut().extend(texts);
    }
}
