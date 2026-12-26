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
