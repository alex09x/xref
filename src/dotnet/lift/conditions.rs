/*
 * XRef — the conditions of IL branches as C# writes them (#343)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! `brtrue` tests an integer against 0, a reference against `null` and a value of an enum type
//! against the member that is 0; the opposite of a comparison is the opposite operator.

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
        let value = value.text.as_str();
        match self.type_of(value) {
            Some(ty) if INTEGERS.contains(&ty) => format!("{value} {equal} 0"),
            Some(ty) if ty == "string" || ty == "object" || ty.ends_with(']') => format!("{value} {equal} null"),
            _ if want => value.to_owned(),
            _ => negate(value),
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

/// `!(x)`, or the opposite comparison.
fn negate(value: &str) -> String {
    for (op, opposite) in [(" == ", " != "), (" != ", " == "), (" < ", " >= "), (" > ", " <= ")] {
        if let Some(inner) = value.strip_prefix('(').and_then(|v| v.strip_suffix(')'))
            && inner.matches(op).count() == 1
            && !inner.contains('(')
        {
            return format!("({})", inner.replace(op, opposite));
        }
    }
    if is_simple(value) { format!("!{value}") } else { format!("!({})", strip_parens(value)) }
}

fn strip_parens(value: &str) -> &str {
    value.strip_prefix('(').and_then(|v| v.strip_suffix(')')).filter(|inner| !inner.contains('(')).unwrap_or(value)
}

/// The operator of a two-operand branch, and the operator of its opposite.
pub(super) fn comparison(name: &str) -> (&'static str, &'static str) {
    match name.trim_end_matches(".s").trim_end_matches(".un") {
        "beq" => ("==", "!="),
        "bne" => ("!=", "=="),
        "bge" => (">=", "<"),
        "bgt" => (">", "<="),
        "ble" => ("<=", ">"),
        "blt" => ("<", ">="),
        _ => ("?", "!?"),
    }
}
