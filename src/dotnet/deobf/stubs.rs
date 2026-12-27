/*
 * XRef — stubs that forward their arguments to one method, perhaps through a delegate field (#371)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A stub is a static method whose body, in the order it runs, loads its arguments, perhaps a
//! delegate field first, calls the delegate's `Invoke` or a method directly, and returns.

use std::collections::HashMap;

use super::{Analysis, walk};
use crate::dotnet::assembly::MethodDef;
use crate::dotnet::il::{Instruction, Operand};
use crate::dotnet::tables::{METHOD_DEF, row_of, table_of};

impl Analysis<'_> {
    /// The instructions of `MethodDef` row `row` in the order they run when it does not branch,
    /// else none: a stub may start with a jump over dead code (#514).
    pub(super) fn run(&self, row: u32) -> Vec<&Instruction> {
        crate::dotnet::lift::flow::straight(self.code(row)).unwrap_or_default()
    }

    /// The stubs and the methods they forward to, and which of them call their target directly.
    pub(super) fn read_stubs(&mut self) {
        let stubs: HashMap<u32, u32> =
            self.assembly.methods.iter().filter_map(|method| Some((method.token, self.stub_target(method)?))).collect();
        self.direct = stubs
            .keys()
            .copied()
            .filter(|&stub| self.run(row_of(stub)).first().is_none_or(|i| i.name != "ldsfld"))
            .collect();
        self.stubs = stubs;
    }

    fn stub_target(&self, method: &MethodDef) -> Option<u32> {
        let sig = self.assembly.method_sig(method.token)?;
        if sig.has_this || method.flags & 0x10 == 0 || method.name.starts_with('.') {
            return None;
        }
        let code = self.run(row_of(method.token));
        let (field, rest) = match code.split_first() {
            Some((first, rest)) if first.name == "ldsfld" => (Some(first.operand.clone()), rest),
            _ => (None, code.as_slice()),
        };
        let count = sig.params.len();
        let (last, body) = rest.split_last()?;
        let (call, args) = body.split_last()?;
        if last.name != "ret" || args.len() != count {
            return None;
        }
        for (index, arg) in args.iter().enumerate() {
            let loaded = match (arg.name, &arg.operand) {
                ("ldarg.s" | "ldarg", Operand::Var(at)) => usize::from(*at),
                (name, Operand::None) if name.starts_with("ldarg.") => {
                    usize::try_from(walk::short_value(name)?).ok()?
                }
                _ => return None,
            };
            if loaded != index {
                return None;
            }
        }
        let Operand::Token(token) = call.operand else { return None };
        match field {
            Some(Operand::Token(field)) => {
                let invoke = self.assembly.method_name(token).ends_with("::Invoke");
                (matches!(call.name, "call" | "callvirt") && invoke).then(|| self.delegates.get(&field).copied())?
            }
            _ => (call.name == "call" && token != method.token && table_of(token) == METHOD_DEF).then_some(token),
        }
    }
}
