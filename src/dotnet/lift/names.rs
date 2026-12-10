/*
 * XRef — what `c` makes of obfuscated expressions and calls: folds, stub targets, decrypted text (#371)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! The lifter builds expressions as text. Literal operands of an operator fold into one literal;
//! a static field holding one constant reads as that constant; a call of a proxy stub names the
//! method the stub reaches (`Calc.Add(2, 3) /* via Stubs.P0 */`); a decryptor call with constant
//! arguments carries the text it returns (`Strings.S(14) /* "connect failed" */`).

use super::Lifter;
use crate::dotnet::deobf::fold;
use crate::dotnet::deobf::report::via;

impl Lifter<'_> {
    /// Fold the operator `name` when its operands on the stack are literals; whether it did.
    pub(super) fn fold(&mut self, name: &str) -> bool {
        fold::fold_texts(name, &mut self.stack)
    }

    /// The constant a static field holds, as a literal.
    pub(super) fn static_constant(&self, field: u32) -> Option<String> {
        self.deobf.constants.get(&field).map(|value| value.text())
    }

    /// The constant the field `field` of `object` holds, when `object` is the text of the static
    /// field loaded last and that struct field holds one.
    pub(super) fn struct_constant(&self, object: &str, field: u32) -> Option<String> {
        let (owner, text) = self.last_static.as_ref()?;
        (text == object).then(|| self.deobf.fields.get(&(*owner, field)).map(|value| value.text()))?
    }

    /// The method a call of `token` at the current offset reaches, and the note for the stub it
    /// goes through.
    pub(super) fn call_target(&self, token: u32) -> (u32, Option<String>) {
        match self.deobf.forward_at(token, crate::dotnet::tables::row_of(self.current), self.offset) {
            Some((target, stub)) => (target, Some(via(self.deobf, stub))),
            None => (token, None),
        }
    }

    /// The note with the text a decryptor call returns, when its arguments are literals.
    pub(super) fn decrypted(&self, name: &str, token: u32, args: &[String]) -> Option<String> {
        if name != "call" {
            return None;
        }
        let args: Vec<fold::Const> = args.iter().map(|arg| fold::literal(arg)).collect::<Option<_>>()?;
        let text = self.deobf.decrypt(token, &args)?;
        Some(format!("/* {text:?} */"))
    }
}
