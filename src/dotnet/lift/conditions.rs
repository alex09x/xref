/*
 * XRef — the conditions of IL branches as C# writes them (#343)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! `brtrue` tests an integer against 0, a reference against `null` and a value of an enum type
//! against the member that is 0. The opposite of a comparison is the opposite operator, but not for
//! numbers in floating point: with a NaN neither `a > b` nor `a <= b` holds, and the `.un` form of an
//! instruction holds then (#534).

use super::order::{Source, Value};
use super::{Lifter, is_simple, order};

/// The C# integer types, which a branch on truth compares with 0.
pub(super) const INTEGERS: [&str; 11] =
    ["int", "uint", "long", "ulong", "short", "ushort", "byte", "sbyte", "char", "nint", "nuint"];

impl Lifter<'_> {
    /// `value` as a condition that holds (`want`) or fails: an integer compares with 0, a string,
    /// object or array with `null`, anything else reads as a truth value.
    pub(super) fn truth(&self, value: &order::Value, want: bool) -> String {
        let equal = if want { "!=" } else { "==" };
        if let Some(member) = self.enum_zero(value) {
            return format!("{} {equal} {member}", value.text);
        }
        if let Some(opposite) = value.opposite.as_ref().filter(|_| !want) {
            return opposite.clone();
        }
        let value = value.text.as_str();
        match self.type_of(value) {
            Some(ty) if INTEGERS.contains(&ty) => format!("{value} {equal} 0"),
            Some(ty) if ty == "string" || ty == "object" || ty.ends_with(']') => format!("{value} {equal} null"),
            _ if want => value.to_owned(),
            _ if is_simple(value) => format!("!{value}"),
            _ => crate::opposite::invert(value),
        }
    }

    /// Whether `value` is a number in floating point.
    pub(super) fn is_real(&self, value: &Value) -> bool {
        let real = |ty: &str| matches!(ty, "float" | "double");
        let literal = || value.text.contains(['.', 'E', 'N']) && value.text.parse::<f64>().is_ok();
        let typed = || match value.source {
            // `Nullable<double>.Value` returns the type argument.
            Some(Source::Call(token)) => self.assembly.instance_return(token).is_some_and(|ty| real(&ty)),
            Some(source) => self.type_from(source).is_some_and(|ty| real(&ty)),
            None => self.type_of(&value.text).is_some_and(real),
        };
        value.real || literal() || typed()
    }

    /// The comparison that the instruction `name` makes of `left` and `right`, and its opposite.
    pub(super) fn compared(&self, name: &str, left: Value, right: Value) -> (String, String) {
        let (mut op, mut other) = comparison(name);
        // `x > null` (cgt.un) is how C# compiles `x != null`.
        if op == ">" && right.text == "null" {
            (op, other) = ("!=", "==");
        }
        let ordered = !matches!(op, "==" | "!=");
        let real = ordered && (self.is_real(&left) || self.is_real(&right));
        let (left, right) = self.named_constants(op, left, right);
        let [holds, fails] = [op, other].map(|op| format!("{left} {op} {right}"));
        match (real, name.contains(".un")) {
            (false, _) => (holds, fails),
            (true, false) => (holds.clone(), format!("!({holds})")),
            (true, true) => (format!("!({fails})"), fails),
        }
    }

    /// The declared type of an argument or local named `value`, or of a temporary keeping one.
    pub(super) fn type_of(&self, value: &str) -> Option<&str> {
        let names = &self.names;
        let arg = names.args.iter().position(|name| name == value).and_then(|index| names.arg_types.get(index));
        let local =
            || names.locals.iter().position(|name| name == value).and_then(|index| names.local_types.get(index));
        arg.or_else(local).or_else(|| self.temp_types.get(value)).map(String::as_str)
    }
}

/// The operator of a branch or a test with two operands, and the operator of its opposite.
pub(super) fn comparison(name: &str) -> (&'static str, &'static str) {
    match name.trim_end_matches(".s").trim_end_matches(".un") {
        "beq" | "ceq" => ("==", "!="),
        "bne" => ("!=", "=="),
        "bge" => (">=", "<"),
        "bgt" | "cgt" => (">", "<="),
        "ble" => ("<=", ">"),
        "blt" | "clt" => ("<", ">="),
        _ => ("?", "!?"),
    }
}
