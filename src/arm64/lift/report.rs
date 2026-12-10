/*
 * XRef — AArch64: pseudo-C text for dump and diff-c, constant call arguments for callargs
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! What other commands take from the lifter: the pseudo-C of one function as a string (`dump`,
//! `diff-c`), and the constant argument values of every direct call (`callargs`), read from the
//! argument registers `x0` to `x7` the lifter gives at each `bl`.

use std::collections::HashMap;
use std::error::Error;
use std::io::Write;

use rayon::prelude::*;

use super::{call_reads, decode_function, lift_function};
use crate::callargs::{Call, CallArgsOptions, Keep, Slot, Source};
use crate::commands::Res;
use crate::image::Image;

/// The pseudo-C `c` prints for the function holding `va`.
pub fn text(image: &Image, va: u64) -> Result<String, Box<dyn Error>> {
    let mut out = Vec::new();
    super::c(image, va, &mut out)?;
    Ok(String::from_utf8(out)?)
}

/// A constant the lifter writes: a decimal or `0x` hex number.
fn constant(text: &str) -> Option<u64> {
    text.strip_prefix("0x").map_or_else(|| text.parse().ok(), |hex| u64::from_str_radix(hex, 16).ok())
}

/// The direct calls of every function that `keep` accepts, with their constant arguments.
fn calls(image: &Image, keep: &Keep<'_>) -> Vec<Call> {
    let mut found: Vec<Call> = image
        .functions
        .par_iter()
        .flat_map_iter(|range| {
            let cache = std::cell::RefCell::new(HashMap::new());
            let reads = |target| call_reads(image, &cache, target);
            let lifted = decode_function(image, range.clone(), &reads).map(|f| lift_function(image, &f).calls);
            lifted.unwrap_or_default().into_iter().filter_map(move |(ip, target, arguments)| {
                let callee = image.function_at(target).map_or(target, |f| f.start);
                let args: Vec<(Slot, u64)> = (arguments.iter().enumerate())
                    .filter_map(|(index, value)| Some((Slot::Reg(index), constant(value)?)))
                    .collect();
                keep(callee, &args).then(|| Call { ip, function: range.clone(), callee, tail: false, args })
            })
        })
        .collect();
    found.sort_by_key(|call| call.ip);
    found
}

/// `xref callargs N` on arm64 code: the `callargs` report over the lifter's call arguments.
pub fn callargs(image: &Image, options: &CallArgsOptions, out: &mut dyn Write) -> Res {
    let source = Source {
        calls: &|keep| calls(image, keep),
        slot: &|slot| match slot {
            Slot::Reg(index) | Slot::Stack(index) => format!("x{index}"),
        },
        how: "the values the AAPCS64 lifter gives x0 to x7 at each bl",
    };
    crate::callargs::report(image, options, &source, out)
}
