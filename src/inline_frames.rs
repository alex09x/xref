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
