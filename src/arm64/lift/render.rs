/*
 * XRef — AArch64 pseudo-C: the header, signature and declarations of `c` (#373)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! `xref c` on arm64 code: a header naming the parameters (`x0` to `x7` and `d0` to `d7` read
//! before written) with their registers and types, the signature, the declarations of the
//! function's variables and stack slots, then the structured statements.

use std::collections::BTreeMap;
use std::io::Write;

use super::types::Facts;
use super::{Function, Returned, decode_function, lift_function, signature, vars};
use crate::c_types::Types;
use crate::commands::Res;
use crate::divide::Variables;
use crate::image::Image;

/// The parameter registers of a decoded function, in order: `x0`.. (by the highest one read),
/// then `v0`.. (32 and up), then `x8` when it brings where a returned object goes.
pub fn parameters(function: &Function, integer: u64) -> Vec<usize> {
    let count = (64 - (integer & 0xff).leading_zeros()) as usize;
    let floats = (function.live_in.first().copied().unwrap_or(0) >> 32) & 0xff;
    let float_count = (64 - floats.leading_zeros()) as usize;
    let sret = (integer & (1 << super::state::SRET) != 0).then_some(super::state::SRET);
    (0..count).chain((0..float_count).map(|n| 32 + n)).chain(sret).collect()
}

/// `xref c ADDR` on arm64 code.
pub fn c(image: &Image, va: u64, out: &mut dyn Write) -> Res {
    let range = image.function_at(va).ok_or_else(|| format!("{va:#x}: no function holds this address"))?;
    let function = decode_function(image, range.clone(), &|target| signature::of(image, target))
        .ok_or("the function's bytes do not read")?;
    let lifted = lift_function(image, &function);
    let facts = Facts::of(&function).with_numbers(lifted.numbers);
    let name = crate::names::c_name(image, range.start);
    let registers = parameters(&function, lifted.parameters);
    let params: BTreeMap<usize, String> = (registers.iter().enumerate())
        .map(|(index, &register)| {
            (register, if register == super::state::SRET { "sret".to_owned() } else { format!("arg_{index}") })
        })
        .collect();
    writeln!(out, "/*")?;
    writeln!(
        out,
        " * {name} — {:#x}..{:#x} ({} bytes; arm64, AAPCS64)",
        range.start,
        range.end,
        range.end - range.start
    )?;
    if !registers.is_empty() {
        let entries: Vec<String> = (registers.iter())
            .map(|&register| {
                // `sret` is by definition where the returned object goes: a pointer.
                let (shown, ty) = if register == super::state::SRET {
                    ("x8".to_owned(), "ptr".to_owned())
                } else {
                    (facts.param_register(register), facts.param_short(register).to_string())
                };
                format!("{} ({shown}): {ty}", params[&register])
            })
            .collect();
        writeln!(out, " *   params: {}", entries.join(", "))?;
    }
    let (returned, register) = match lifted.returned {
        Returned::Nothing => ("void", None),
        Returned::Integer => (facts.return_ty(), Some(facts.return_register())),
        Returned::Float(ty) => (ty, Some(if ty == "f32" { "s0" } else { "d0" }.to_owned())),
    };
    writeln!(out, " *   return: {returned}{}", register.map_or_else(String::new, |register| format!(" ({register})")))?;
    writeln!(out, " */")?;
    let signature: Vec<String> = (registers.iter())
        .map(|&register| {
            let ty = if register == super::state::SRET { "void *" } else { facts.param_ty(register) };
            declare(ty, &params[&register])
        })
        .collect();
    writeln!(out, "{} {name}({}) {{", returned.trim_end(), signature.join(", "))?;
    let lines = crate::cfg::structure(lifted.blocks);
    // A parameter that the function does not read has no register: a result in `x0` is another variable.
    let read = function.live_in.first().copied().unwrap_or(0);
    let unread = registers.iter().map(|&register| 1 << register).filter(|register| read & register == 0);
    let apart = unread.fold(lifted.apart, |set, register| set | register);
    let renamed = vars::rename(&lines, &facts, &params, apart);
    let joined = crate::joined_flags::declarations(&renamed.body).collect();
    let text = [renamed.declarations, joined, renamed.body].concat().join("\n");
    // A multiply by a magic number and shifts that divide by a constant (#543).
    let types = Types::declarations(signature.iter().map(String::as_str).chain(text.lines()));
    let types = super::results::typed(types, &function, &|target| super::callee_at(image, target));
    let types = if lifted.returned == Returned::Integer { types.returning(facts.return_ty()) } else { types };
    let number = |name: &str, signed: bool, bits| {
        // C divides no address: `(u64)ptr_6 / 125`.
        let address =
            name.starts_with("ptr_") || signature.iter().any(|parameter| parameter.ends_with(&format!("*{name}")));
        if address {
            return crate::c_types::cast(name, if signed { "i" } else { "u" }, bits);
        }
        types.as_number(name, signed, bits)
    };
    let (bits, negative) = (|name: &str| types.bound(name), |name: &str| types.is_negative(name));
    let cast = |text: &str, part, after: &str| types.cast_for(text, part, after);
    let dividends = Variables { number: &number, bits: &bits, negative: &negative, cast: &cast };
    writeln!(out, "{}", crate::divide::simplify_sides(&text, &dividends))?;
    writeln!(out, "}}")?;
    Ok(())
}

/// `T name`, or `T *name` for a pointer type.
fn declare(ty: &str, name: &str) -> String {
    if ty.ends_with('*') { format!("{ty}{name}") } else { format!("{ty} {name}") }
}
