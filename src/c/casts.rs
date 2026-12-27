/*
 * XRef — casts to the type that a variable has already (#483)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! `(i32)v_1` of a variable that is declared as `i32` is `v_1`, and so is `(i32)(u32)v_1`. Sign-extending loads and moves print
//! such a cast before the types of the variables are known.

use std::collections::HashMap;

const SIGNED: [&str; 3] = ["i8", "i16", "i32"];

const fn is_word(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

/// The variables that `line` declares with one of [`SIGNED`]: parameters and locals.
fn declared(line: &str) -> impl Iterator<Item = (&str, &'static str)> {
    SIGNED.into_iter().flat_map(move |ty| {
        line.match_indices(ty).filter_map(move |(at, _)| {
            let before = at.checked_sub(1).map(|at| line.as_bytes()[at]);
            let name = line[at + ty.len()..].strip_prefix(' ')?;
            let name = &name[..name.bytes().take_while(|&byte| is_word(byte)).count()];
            let starts = before.is_none_or(|byte| matches!(byte, b' ' | b'('));
            (starts && !name.is_empty()).then_some((name, ty))
        })
    })
}

/// `text` without `(f32)` in front of a variable that is declared as `f32`.
fn drop_single(text: &str) -> String {
    let mut out = text.to_owned();
    for line in text.lines().filter(|line| !line.starts_with(" *")) {
        for name in line.match_indices("f32 ").filter_map(|(at, _)| {
            let starts = matches!(line[..at].bytes().last(), None | Some(b' ' | b'('));
            let rest = &line[at + 4..];
            let name = &rest[..rest.bytes().take_while(|&byte| is_word(byte)).count()];
            // A line in the body gives its variable a value, and the one of a register can change its type.
            (starts && (name.starts_with("zmm") || name.starts_with("arg_f"))).then_some(name)
        }) {
            out = out.replace(&format!("(f32)({name})"), name);
        }
    }
    out
}

/// `text` without the casts that change nothing.
pub fn drop_redundant(text: &str) -> String {
    let single = drop_single(text);
    let text = single.as_str();
    let mut types: HashMap<&str, &str> = HashMap::new();
    for line in text.lines().filter(|line| !line.starts_with(" *")) {
        types.extend(declared(line));
    }
    if types.is_empty() || !SIGNED.iter().any(|ty| text.contains(&format!("({ty})"))) {
        return text.to_owned();
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("(i") {
        let (before, from) = rest.split_at(at);
        out.push_str(before);
        let cast = SIGNED.iter().find_map(|ty| {
            let value = from[1..].strip_prefix(*ty)?.strip_prefix(')')?;
            // `(i32)(u32)v_1` goes there and back.
            let back = value.strip_prefix("(u").and_then(|rest| rest.strip_prefix(&ty[1..])?.strip_prefix(')'));
            Some((*ty, back.unwrap_or(value)))
        });
        let same = cast.is_some_and(|(ty, value)| {
            let name = &value[..value.bytes().take_while(|&byte| is_word(byte)).count()];
            // `f(i32)x` cannot be: a word in front of the bracket makes it a call.
            let called = before.bytes().last().is_some_and(is_word);
            let whole = !value[name.len()..].starts_with(['[', '(', '.']) && !value[name.len()..].starts_with("->");
            !called && whole && types.get(name) == Some(&ty)
        });
        let kept = if same { from.len() - cast.map_or(0, |(_, value)| value.len()) } else { 2 };
        if !same {
            out.push_str(&from[..2]);
        }
        rest = &from[kept..];
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::drop_redundant;

    #[test]
    fn a_float_variable_needs_no_cast_to_float() {
        let text = "f32 f(f32 arg_f0, f64 arg_f1) {\n  f32 zmm2;\n  f64 zmm3;\n  return ((f32)(zmm2) * (f32)(zmm3)) + (f32)(arg_f0) + (f32)(arg_f1);\n}";
        let kept = "f32 f(f32 arg_f0, f64 arg_f1) {\n  f32 zmm2;\n  f64 zmm3;\n  return (zmm2 * (f32)(zmm3)) + arg_f0 + (f32)(arg_f1);\n}";
        assert_eq!(drop_redundant(text), kept);
    }

    #[test]
    fn a_cast_to_the_declared_type_is_left_out() {
        let text = "i64 pick(i32 arg_0, u32 arg_1) {\n  i32 v_1 = 5;\n  i64 v_2 = (i32)arg_0 + (i32)arg_1;\n  return ((u64 *)t)[(i32)v_1] + (i32)(u32)v_1 + (i8)v_1;\n}\n";
        let kept = "i64 pick(i32 arg_0, u32 arg_1) {\n  i32 v_1 = 5;\n  i64 v_2 = arg_0 + (i32)arg_1;\n  return ((u64 *)t)[v_1] + v_1 + (i8)v_1;\n}\n";
        assert_eq!(drop_redundant(text), kept);
        let other = "u32 f(u32 arg_0) {\n  return (i32)arg_0;\n}\n";
        assert_eq!(drop_redundant(other), other);
    }
}
