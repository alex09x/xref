/*
 * XRef — `run`: execute one function of the image in an x86-64 interpreter
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! `xref run`: an in-house interpreter for the integer and SSE/SSE2 subset of x86-64, decoded with
//! iced-x86, running one function over the image's loadable segments with given registers, memory
//! and stubbed calls, once or for every line of a cases file. It reports the returned registers
//! and the memory written, or why it stopped; whatever it does not reproduce exactly is a stop,
//! never a guess.

mod alu;
mod batch;
mod bits;
mod case;
mod control;
mod cpu;
mod exec;
mod filled;
mod fp;
mod helpers;
mod int_ops;
mod machine;
mod mapping;
mod memory;
mod muldiv;
mod report;
mod sse;
mod sse_convert;
mod sse_float;
mod sse_int;
mod stop;
mod strings;

#[cfg(test)]
mod emu_run_tests;

use std::fs::File;
use std::io::{BufRead, BufReader, Write};

use crate::image::Image;

/// The inputs of `xref run`.
pub struct RunOptions<'o> {
    pub addr: &'o str,
    pub args: &'o [String],
    pub mem: &'o [String],
    pub stubs: &'o [String],
    /// A JSON-lines file of cases (`-` for stdin).
    pub cases: Option<&'o str>,
    pub max_steps: u64,
    pub json: bool,
}

pub fn run(image: &Image, options: &RunOptions<'_>, out: &mut dyn Write) -> crate::commands::Res {
    let entry = crate::graph::resolve_addr(image, options.addr)?;
    // Started past its first instruction a function runs without its prologue: the frame, the
    // saved registers and every value set before that point are missing.
    if let Some(function) = image.function_at(entry).filter(|function| function.start != entry) {
        return Err(format!(
            "{entry:#x} is inside the function {:#x}..{:#x}; `run` starts a function at its first instruction",
            function.start, function.end
        )
        .into());
    }
    let case = case::Case::parse(options.args, options.mem, options.stubs)?;
    let mut emulator = exec::Emulator::new(image)?;
    emulator.check(&case)?;
    if let Some(path) = options.cases {
        let mut input: Box<dyn BufRead> = if path == "-" {
            Box::new(std::io::stdin().lock())
        } else {
            Box::new(BufReader::new(File::open(path).map_err(|error| format!("{path}: {error}"))?))
        };
        let failed = batch::run(&mut emulator, entry, &case, &mut input, options.max_steps, out)?;
        if failed > 0 {
            return Err(format!("{failed} malformed case line(s); see their `error` lines").into());
        }
        return Ok(());
    }
    let outcome = emulator.run(entry, &case, options.max_steps);
    report::write(&outcome, options.json, out)?;
    Ok(())
}
