/*
 * xref — Ultra blazing fast cross-references of an x86-64 ELF binary
 * Copyright (c) 2026 Alexander Panasenko
 *
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! The methods `c` and `dump` are asked for, one after another or each to its own file.

use std::io::Write;
use std::path::Path;
use std::time::{Duration, Instant};

use rayon::prelude::*;

use super::c;
use crate::commands::Res;
use crate::dotnet::assembly::Assembly;
use crate::dotnet::deobf::Analysis;
use crate::image::Image;

/// One method of `c --out`: its file, its text, how many of its gotos have no label and how
/// long it took, or why it failed.
type Rendered = Result<(String, Vec<u8>, usize, Duration), String>;

/// `xref c ADDR...` on an assembly: each method holding an address as pseudo-C#, with what the
/// obfuscation hides read once for all of them (#371). With `dir`, each method goes to
/// `<dir>/<start>.cs`, lifted in parallel, and a line per file says its path, size and time.
pub fn methods(image: &Image, assembly: &Assembly, addrs: &[u64], dir: Option<&Path>, out: &mut dyn Write) -> Res {
    let deobf = Analysis::new(image, assembly);
    let Some(dir) = dir else {
        return addrs
            .iter()
            .try_for_each(|&va| shared(image, assembly, &deobf, va, Some(MOST_SHARED), out).map(|_| ()));
    };
    // The run-time pass runs once, before the methods that read its keys and texts.
    deobf.decrypted();
    let rendered: Vec<Rendered> = addrs
        .par_iter()
        .map(|&va| {
            let started = Instant::now();
            let named = assembly.methods_named(va);
            let start = named.first().and_then(|method| method.body.as_ref()).map_or(va, |(start, _)| *start);
            // One of several methods that share a body, by its token, has a file of its own.
            let alone = assembly.methods_at(va).is_empty() && assembly.methods_at(start).len() > 1;
            let file = if alone { format!("{start:#x}-{va:08x}.cs") } else { format!("{start:#x}.cs") };
            let mut text = Vec::new();
            let missing = shared(image, assembly, &deobf, va, None, &mut text).map_err(|error| error.to_string())?;
            Ok((file, text, missing, started.elapsed()))
        })
        .collect();
    std::fs::create_dir_all(dir)?;
    let mut incomplete = 0;
    for item in rendered {
        let (file, text, missing, elapsed) = item?;
        incomplete += usize::from(missing > 0);
        let path = dir.join(file);
        std::fs::write(&path, &text)?;
        writeln!(out, "{}  {} bytes  {elapsed:.1?}", path.display(), text.len())?;
    }
    if incomplete > 0 {
        writeln!(out, "{incomplete} listings have a goto to a place they do not show: `is not in this listing`")?;
    }
    Ok(())
}

/// How many of the methods that share a body `c` prints in full when it writes no files.
const MOST_SHARED: usize = 8;

/// The methods whose body holds `va`, one after another: each has its own declaration, and the same
/// IL can read in another way with it (#465). With `most`, the others are only named. Returns how
/// many of their gotos go to a place the listing does not show.
fn shared(
    image: &Image,
    assembly: &Assembly,
    deobf: &Analysis,
    va: u64,
    most: Option<usize>,
    out: &mut dyn Write,
) -> Result<usize, Box<dyn std::error::Error>> {
    let methods = assembly.methods_named(va);
    if methods.is_empty() {
        return Err(format!("{va:#x}: no method body holds this address").into());
    }
    let shown = most.unwrap_or(methods.len()).min(methods.len());
    let mut missing = 0;
    for method in &methods[..shown] {
        missing += c(image, assembly, deobf, method, out)?;
    }
    if shown < methods.len() {
        writeln!(out, "// {} more methods share this body; `c TOKEN` shows one:", methods.len() - shown)?;
        for method in &methods[shown..] {
            writeln!(out, "//   {:#010x}  {}", method.token, assembly.method_name(method.token))?;
        }
    }
    Ok(missing)
}
