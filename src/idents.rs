/*
 * xref — Ultra blazing fast cross-references of an x86-64 ELF binary
 * Copyright (c) 2026 Alexander Panasenko
 *
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A variable in the text of an expression, as a whole word.

/// Whether `name` is one that the lifter gives to a variable, a type or a constant.
fn is_local(name: &str) -> bool {
    const NUMBERED: [&str; 7] = ["v_", "ptr_", "flag_", "arg_", "arg_f", "x87_", "zmm"];
    const PLACED: [&str; 14] = [
        "fp_", "old_", "slot_", "slot_m", "prod_", "ret_", "bits_", "mask_", "lhs_", "rhs_", "div_", "swapped_",
        "cc_b_", "cc_e_",
    ];
    const WORDS: [&str; 12] = [
        "void", "const", "usize", "struct", "NULL", "INFINITY", "NAN", "return", "sw_idx", "M_PIl", "M_LN2l",
        "M_LOG2El",
    ];
    let digits = |rest: &str| !rest.is_empty() && rest.bytes().all(|byte| byte.is_ascii_digit());
    let hex = |rest: &str| {
        rest.split('_')
            .next()
            .is_some_and(|at| !at.is_empty() && at.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f')))
    };
    let bits = ["unk", "u", "i", "f"].iter().find_map(|kind| name.strip_prefix(kind));
    bits.is_some_and(|bits| matches!(bits, "8" | "16" | "32" | "64" | "80" | "128"))
        || WORDS.contains(&name)
        || NUMBERED.iter().any(|start| name.strip_prefix(start).is_some_and(digits))
        || PLACED.iter().any(|start| name.strip_prefix(start).is_some_and(hex))
}

/// Whether `expr` names something that is neither a local variable, a type nor a function: a global variable.
pub fn has_global(expr: &str) -> bool {
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let mut start = 0;
    expr.split(|c| !word(c)).any(|name| {
        let at = start;
        start += name.len() + 1;
        let called = expr[at + name.len()..].starts_with('(');
        name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') && !called && !is_local(name)
    })
}

pub fn has_ident(expr: &str, ident: &str) -> bool {
    !ident.is_empty()
        && expr.match_indices(ident).any(|(idx, _)| {
            let prev_ok =
                idx == 0 || !expr.as_bytes()[idx - 1].is_ascii_alphanumeric() && expr.as_bytes()[idx - 1] != b'_';
            let end = idx + ident.len();
            let next_ok =
                end == expr.len() || !expr.as_bytes()[end].is_ascii_alphanumeric() && expr.as_bytes()[end] != b'_';
            prev_ok && next_ok
        })
}

pub fn replace_ident(expr: &str, ident: &str, rep: &str) -> String {
    if !has_ident(expr, ident) {
        return expr.to_owned();
    }
    let (mut out, mut last) = (String::with_capacity(expr.len()), 0);
    for (idx, _) in expr.match_indices(ident) {
        let prev_ok = idx == 0 || !expr.as_bytes()[idx - 1].is_ascii_alphanumeric() && expr.as_bytes()[idx - 1] != b'_';
        let end = idx + ident.len();
        let next_ok =
            end == expr.len() || !expr.as_bytes()[end].is_ascii_alphanumeric() && expr.as_bytes()[end] != b'_';
        if prev_ok && next_ok {
            out.push_str(&expr[last..idx]);
            out.push_str(rep);
            last = end;
        }
    }
    out.push_str(&expr[last..]);
    out
}

#[cfg(test)]
mod tests {
    use super::has_global;

    #[test]
    fn a_name_that_is_no_local_variable_is_global() {
        for global in ["(f64)count", "v_1 + g1", "(*(u32 *)(own) + fp_1)", "flag_ready"] {
            assert!(has_global(global), "{global}");
        }
        for local in ["(f64)(i32)(v_1 & 0x3ff)", "sqrt(fp_1) * M_PIl", "(f80)slot_18 / arg_0", "(const u8 *)ptr_2 + 7"]
        {
            assert!(!has_global(local), "{local}");
        }
    }
}
