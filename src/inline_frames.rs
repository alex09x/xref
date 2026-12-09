/*
 * XRef — the inline chain at an address, from DWARF (as `addr2line -i`)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! The source frames at a code address: the functions inlined there, innermost first, each with
//! the place it is at (the innermost from the line table, an outer one at the call it inlined),
//! then the function the code belongs to.

use serde::Serialize;

use crate::image::Image;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct InlineFrame {
    /// The function, demangled; `None` when the DWARF does not name it.
    pub function: Option<String>,
    pub file: Option<String>,
    pub line: Option<u32>,
}

impl std::fmt::Display for InlineFrame {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.function.as_deref().unwrap_or("??"))?;
        if let Some(file) = &self.file {
            write!(f, " at {file}")?;
            if let Some(line) = self.line {
                write!(f, ":{line}")?;
            }
        }
        Ok(())
    }
}

/// The frames at each of `addresses` (static addresses of `image`); empty for every address when
/// the image has no DWARF.
pub fn frames_at(image: &Image, addresses: &[u64]) -> Result<Vec<Vec<InlineFrame>>, String> {
    let empty = || vec![Vec::new(); addresses.len()];
    let Ok(file) = object::File::parse(&*image.data) else { return Ok(empty()) };
    let sections = crate::debug_info::sections(&file, Some(&image.metadata.expanded_debug))?;
    if !sections.contains_key(&gimli::SectionId::DebugInfo) {
        return Ok(empty());
    }
    let dwarf = crate::debug_info::dwarf(&sections);
    let context = addr2line::Context::from_dwarf(dwarf).map_err(|error| format!("DWARF: {error}"))?;
    Ok(addresses.iter().map(|&address| frames(&context, address)).collect())
}

fn frames<R: gimli::Reader>(context: &addr2line::Context<R>, address: u64) -> Vec<InlineFrame> {
    let mut found = Vec::new();
    let Ok(mut iter) = context.find_frames(address).skip_all_loads() else { return found };
    while let Ok(Some(frame)) = iter.next() {
        let function = frame.function.as_ref().and_then(|function| function.raw_name().ok()).map(|name| {
            // Rust symbols read as paths, without crate hashes; other names stay as written.
            format!("{:#}", rustc_demangle::demangle(&name))
        });
        let (file, line) = frame.location.map_or((None, None), |place| (place.file.map(str::to_owned), place.line));
        found.push(InlineFrame { function, file, line });
    }
    found
}

type Owned = gimli::EndianArcSlice<gimli::LittleEndian>;

/// The inline chains of one image, read from one DWARF context kept open (owned, so it can be
/// kept with an analysis), with the chains already asked for.
pub struct Index {
    context: Option<addr2line::Context<Owned>>,
    cache: std::collections::HashMap<u64, std::sync::Arc<Vec<InlineFrame>>>,
}

impl Index {
    /// The index of `image`; without DWARF every address has no frames.
    pub fn new(image: &Image) -> Self {
        let context = object::File::parse(&*image.data).ok().and_then(|file| {
            let sections = crate::debug_info::sections(&file, Some(&image.metadata.expanded_debug)).ok()?;
            if !sections.contains_key(&gimli::SectionId::DebugInfo) {
                return None;
            }
            let load = |id: gimli::SectionId| -> Result<Owned, std::convert::Infallible> {
                let bytes = sections.get(&id).map_or(&[][..], AsRef::as_ref);
                Ok(gimli::EndianArcSlice::new(std::sync::Arc::from(bytes), gimli::LittleEndian))
            };
            let dwarf = match gimli::Dwarf::load(load) {
                Ok(dwarf) => dwarf,
                Err(never) => match never {},
            };
            addr2line::Context::from_dwarf(dwarf).ok()
        });
        Self { context, cache: std::collections::HashMap::new() }
    }

    /// The frames at `address`, innermost first; empty without DWARF for it.
    pub fn at(&mut self, address: u64) -> std::sync::Arc<Vec<InlineFrame>> {
        if let Some(found) = self.cache.get(&address) {
            return found.clone();
        }
        let found =
            std::sync::Arc::new(self.context.as_ref().map(|context| frames(context, address)).unwrap_or_default());
        self.cache.insert(address, found.clone());
        found
    }
}
