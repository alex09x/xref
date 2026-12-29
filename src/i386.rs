/*
 * XRef — 32-bit x86 images: PE32 and ELF32 i386, read for navigation
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Starting with v0.13.0 a 32-bit x86 image is read for its functions, symbols, imports, strings
//! and relocated pointers, and its code is decoded in 32-bit mode (#349). `c` and `args` read its
//! code with the 32-bit conventions ([`conv`]): 4-byte stack slots, arguments from `[esp+4]`.
//! The other commands that lift code (cards, slices, the interpreter) read x86-64 only and refuse it.

use crate::cli::Command;

pub mod conv;
pub mod got;
pub mod outgoing;
pub mod passed;
pub mod pic;

/// The commands that answer on a 32-bit x86 image, as the error names them.
pub const COMMANDS: &str = "func, sym, refs, callers, calls, asm, stats, deps, data, c and args";

/// Whether `command` answers on a 32-bit x86 image.
pub const fn supports(command: &Command) -> bool {
    matches!(
        command,
        Command::Stats
            | Command::Deps(_)
            | Command::Sym { .. }
            | Command::Func { .. }
            | Command::Refs { inline: false, .. }
            | Command::Callers { with_observed: None, .. }
            | Command::Calls { order: false, .. }
            | Command::Asm { .. }
            | Command::Data { .. }
            | Command::C { .. }
            | Command::Args { .. }
    )
}

/// The error for a command that reads x86-64 code only.
pub fn unsupported() -> String {
    format!("this command reads x86-64 code; on a 32-bit x86 image xref answers {COMMANDS}")
}
