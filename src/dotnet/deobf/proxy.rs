/*
 * XRef — proxy stubs that take the delegate they invoke as their last argument (#371)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A stub `static R Stub(A a, ..., D d)` whose body is `ldarg d; ldarg a; ...; callvirt
//! D::Invoke; ret` reaches whatever the delegate passed to it stands for, so its target depends
//! on the call site. A call site reads `Stub(x, ..., Holder.Field)`: the `ldsfld` right before the
//! call names the delegate field, and the method that field stands for is the target there.

use std::collections::{HashMap, HashSet};

use super::Analysis;
use super::walk::short_value;
use crate::dotnet::assembly::MethodDef;
use crate::dotnet::il::{Instruction, Operand};
use crate::dotnet::tables::row_of;

/// The argument index an `ldarg` loads.
fn loaded(instruction: &Instruction) -> Option<usize> {
    match (instruction.name, &instruction.operand) {
        ("ldarg.s" | "ldarg", Operand::Var(at)) => Some(usize::from(*at)),
        (name, Operand::None) if name.starts_with("ldarg.") => usize::try_from(short_value(name)?).ok(),
        _ => None,
    }
}

impl Analysis<'_> {
    /// Whether `method` is a stub invoking its last argument, a delegate, with the others.
    fn delegate_last(&self, method: &MethodDef) -> bool {
        let assembly = self.assembly;
        let Some(sig) = assembly.method_sig(method.token) else { return false };
        if sig.has_this || method.flags & 0x10 == 0 || method.name.starts_with('.') || sig.params.is_empty() {
            return false;
        }
        let code: Vec<&Instruction> = self.code(row_of(method.token)).iter().filter(|i| i.name != "nop").collect();
        let count = sig.params.len();
        let [first, args @ .., call, ret] = code.as_slice() else { return false };
        if ret.name != "ret" || call.name != "callvirt" || loaded(first) != Some(count - 1) || args.len() != count - 1 {
            return false;
        }
        if args.iter().enumerate().any(|(index, arg)| loaded(arg) != Some(index)) {
            return false;
        }
        let Operand::Token(invoke) = call.operand else { return false };
        // The `Invoke` of a delegate type the assembly defines.
        assembly.method(invoke).is_some_and(|m| m.name == "Invoke")
            && assembly
                .method(invoke)
                .and_then(|m| assembly.type_def(m.owner))
                .is_some_and(|ty| ty.extends != 0 && assembly.type_name(ty.extends) == "System.MulticastDelegate")
    }

    /// The stubs taking their delegate last, and the delegate field each call of one passes, by
    /// (`MethodDef` row of the caller, IL offset of the call).
    pub(super) fn read_delegate_stubs(&mut self) {
        let dynamic: HashSet<u32> =
            self.assembly.methods.iter().filter(|m| self.delegate_last(m)).map(|m| m.token).collect();
        let mut sites = HashMap::new();
        if !dynamic.is_empty() {
            for (index, code) in self.code.iter().enumerate() {
                for pair in code.windows(2) {
                    let (load, call) = (&pair[0], &pair[1]);
                    if let ("ldsfld", Operand::Token(field), "call", Operand::Token(stub)) =
                        (load.name, &load.operand, call.name, &call.operand)
                        && dynamic.contains(stub)
                        && self.delegates.contains_key(field)
                    {
                        sites.insert((index as u32 + 1, call.offset), *field);
                    }
                }
            }
        }
        self.dynamic = dynamic;
        self.sites = sites;
    }

    /// The method a call of `token` at `offset` in `MethodDef` row `row` reaches through stubs,
    /// and the first stub, when it is one: a stub taking its delegate last reaches what the
    /// delegate field passed at that call stands for.
    pub fn forward_at(&self, token: u32, row: u32, offset: u32) -> Option<(u32, u32)> {
        if !self.dynamic.contains(&token) {
            return self.forward(token);
        }
        let field = self.sites.get(&(row, offset))?;
        let target = *self.delegates.get(field)?;
        let target = self.forward(target).map_or(target, |(next, _)| next);
        Some((target, token))
    }

    /// Whether a call of `token` passes a delegate as its last argument that `forward_at` drops.
    pub fn takes_delegate(&self, token: u32) -> bool {
        self.dynamic.contains(&token)
    }
}
