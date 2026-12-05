/*
 * XRef — Values the dynamic loader fills into the image, for the `run` interpreter
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A dynamic relocation naming a symbol tells the loader to write something at a place. When it
//! writes the symbol's address (a GOT or PLT slot, or a 64-bit pointer with no offset) the place
//! is an import slot, given a synthetic address that names the import. Anything else the loader
//! writes the interpreter cannot reproduce: a variable of a shared library copied into an
//! executable linked without PIE (`R_X86_64_COPY`: `stdout`, `environ`), an address plus an
//! offset, a 32-bit value, a thread-local offset or descriptor, or what an IFUNC resolver returns
//! (`R_X86_64_IRELATIVE`, which names no symbol). The file holds none of those bytes, so such a
//! place is no import slot, and a read of it stops unless the case wrote it first.

use object::elf;
use object::{Object, ObjectSymbol, ObjectSymbolTable, RelocationFlags, RelocationTarget};

/// What the loader writes at a place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fill {
    /// The symbol's object, copied from a shared library.
    Copy,
    /// A value computed from the symbol.
    Value,
    /// What an IFUNC resolver returns.
    Resolver,
}

/// A place the loader fills: `[start, end)`, the symbol named (empty for a resolver) and what it
/// writes there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Filled {
    pub start: u64,
    pub end: u64,
    pub name: String,
    pub fill: Fill,
}

impl Filled {
    /// The `detail` of a read of the place.
    pub fn read_detail(&self) -> String {
        match self.fill {
            Fill::Copy => format!("a read of `{}`, which the loader copies from a shared library", self.name),
            Fill::Value => format!("a read of a value the loader computes from `{}`", self.name),
            Fill::Resolver => "a read of a slot the loader fills with what an IFUNC resolver returns".to_owned(),
        }
    }
}

/// The places of `file` the loader fills with something other than a symbol's address, in
/// address order, places that overlap merged into the first. A copied object whose symbol gives
/// no size counts as one byte, a value of a relocation type whose width is not known as eight.
pub fn filled(file: &object::File<'_>) -> Vec<Filled> {
    let symbols = file.dynamic_symbol_table();
    let mut found = Vec::new();
    for (place, relocation) in file.dynamic_relocations().into_iter().flatten() {
        let RelocationFlags::Elf { r_type } = relocation.flags() else { continue };
        let index = match relocation.target() {
            RelocationTarget::Symbol(index) => index,
            _ if r_type == elf::R_X86_64_IRELATIVE => {
                found.push(Filled {
                    start: place,
                    end: place.saturating_add(8),
                    name: String::new(),
                    fill: Fill::Resolver,
                });
                continue;
            }
            _ => continue,
        };
        let address = matches!(r_type, elf::R_X86_64_GLOB_DAT | elf::R_X86_64_JUMP_SLOT)
            || (r_type == elf::R_X86_64_64 && relocation.addend() == 0);
        if address {
            continue;
        }
        let symbol = symbols.as_ref().and_then(|table| table.symbol_by_index(index).ok());
        let kind = if r_type == elf::R_X86_64_COPY { Fill::Copy } else { Fill::Value };
        let len = match (kind, r_type, relocation.size()) {
            (Fill::Copy, ..) => symbol.as_ref().map_or(0, ObjectSymbol::size).max(1),
            // A descriptor: the resolver's address and its argument.
            (_, elf::R_X86_64_TLSDESC, _) => 16,
            (_, _, 0) => 8,
            (_, _, bits) => u64::from(bits).div_ceil(8),
        };
        let name = symbol.as_ref().and_then(|symbol| symbol.name().ok()).unwrap_or("?").to_owned();
        found.push(Filled { start: place, end: place.saturating_add(len), name, fill: kind });
    }
    found.sort_by_key(|filled| filled.start);
    let mut merged: Vec<Filled> = Vec::with_capacity(found.len());
    for place in found {
        match merged.last_mut() {
            Some(last) if place.start < last.end => last.end = last.end.max(place.end),
            _ => merged.push(place),
        }
    }
    merged
}

/// The place of `filled` (in address order, not overlapping) that holds `addr`.
pub fn at(filled: &[Filled], addr: u64) -> Option<&Filled> {
    let index = filled.partition_point(|place| place.start <= addr).checked_sub(1)?;
    filled.get(index).filter(|place| addr < place.end)
}
