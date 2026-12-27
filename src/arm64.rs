/*
 * XRef — AArch64 code: aarch64 ELF and arm64 Mach-O images
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! An arm64 image is read for its functions, symbols, strings and relocated pointers like an
//! x86-64 one, and its code is decoded by [`flow`]: `func`, `sym`, `refs`, `callers`, `calls`,
//! `asm`, `src`, `where`, `files`, `stats`, `deps` and `data` answer as they do on x86-64; `path`
//! and `tree` walk the call graph [`graph`] builds, which `match` and `twins` read with the
//! signatures of `crate::matching::arm64`; `c`, `args`, `callargs`, `card`, `slice`, `dump` and
//! `diff-c` read the AAPCS64 lifter [`lift`]; `imm`, `disp`, `const`, `istr` and `table` search
//! the instructions ([`search`]). The other commands that interpret instructions (layouts,
//! the interpreter) read x86-64 only and refuse an arm64 image.

pub mod decode;
pub mod flow;
pub mod graph;
pub mod imm;
pub mod lift;
pub mod listing;
pub mod search;
pub mod text;

pub use lift::SignatureCache;

use crate::cli::Command;

/// The commands that answer on an arm64 image, as the error names them.
pub const COMMANDS: &str = "func, sym, refs, callers, calls, path, tree, asm, c, args, callargs, card, slice --to, \
                                match, twins, dump, diff-c, src, where, files, stats, deps, data, imm, disp, const, istr \
                                and table";

/// Whether `command` answers on an arm64 image.
pub const fn supports(command: &Command) -> bool {
    matches!(
        command,
        Command::Stats
            | Command::Deps(_)
            | Command::Sym { .. }
            | Command::Func { .. }
            | Command::Refs { .. }
            | Command::Istr { .. }
            | Command::Imm { .. }
            | Command::Disp { .. }
            | Command::Const { .. }
            | Command::Table { .. }
            | Command::Callers { with_observed: None, .. }
            | Command::Calls { order: false, .. }
            | Command::Asm { .. }
            | Command::C { out: None, fields: false, only_paths_to: None, .. }
            | Command::Args { filter: None, .. }
            | Command::Path { with_observed: None, .. }
            | Command::Tree { with_observed: None, .. }
            | Command::Dump { fields: false, keep_gotos: false, .. }
            | Command::DiffC { fields: false, .. }
            | Command::Callargs { arg: None, .. }
            | Command::Card { .. }
            | Command::Slice { to: Some(_), to_field: None, fields: false, keep_gotos: false, .. }
            | Command::Match(_)
            | Command::Twins { .. }
            | Command::Src { .. }
            | Command::Where { .. }
            | Command::Files { .. }
            | Command::Data { .. }
    )
}

/// The error for a command that reads x86-64 code only.
pub fn unsupported() -> String {
    format!("this command reads x86-64 code only; on an arm64 image xref answers {COMMANDS}")
}

/// `image`, loaded from `path` for a command that reads x86-64 code only: the second binary of
/// a comparison is refused, like the first, when it holds arm64 code.
pub fn x86_64(image: crate::image::Image, path: &std::path::Path) -> Result<crate::image::Image, String> {
    if image.metadata.arm64 {
        return Err(format!("{}: {}", path.display(), unsupported()));
    }
    if image.metadata.i386 {
        return Err(format!("{}: {}", path.display(), crate::i386::unsupported()));
    }
    Ok(image)
}

/// `image`, loaded from `path` as the second binary of an arm64 comparison: it must hold arm64
/// code too, since pseudo-C of two architectures does not compare line by line.
pub fn same_architecture(image: crate::image::Image, path: &std::path::Path) -> Result<crate::image::Image, String> {
    if !image.metadata.arm64 {
        return Err(format!(
            "{}: this binary holds x86-64 code and the first holds arm64 code; diff-c compares builds of one architecture",
            path.display()
        ));
    }
    Ok(image)
}
