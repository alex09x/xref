/*
 * xref — Ultra blazing fast cross-references of an x86-64 ELF binary
 * Copyright (c) 2026 Alexander Panasenko
 *
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Each call in the code of a function stands once in its pseudo-C. A call that the listing drops, or
//! prints twice because two conditions read its result, tells the reader something false (#470,
//! #471).

use std::collections::BTreeMap;
use std::path::Path;

use rayon::prelude::*;

use crate::image::Image;
use crate::runtime::RuntimeMap;

/// The direct calls of `function`, by the name the pseudo-C gives the callee. Code that only the
/// handling of an exception reaches is not printed, so its calls do not count.
fn calls(image: &Image, function: &std::ops::Range<u64>) -> BTreeMap<String, usize> {
    let mut found = BTreeMap::new();
    crate::scan::decode(image.code(function).unwrap_or_default(), function.start, |ins| {
        let target = crate::graph::call_target(image, ins).filter(|_| crate::listing::goes_out(ins, function));
        if let Some(callee) = target.and_then(|at| image.function_at(at).filter(|callee| callee.start == at)) {
            *found.entry(crate::names::c_name(image, callee.start)).or_default() += 1;
        }
    });
    found
}

/// How often `name(` stands in `body` as a call.
fn printed(body: &str, name: &str) -> usize {
    let word = |c: char| c.is_ascii_alphanumeric() || "_.$:".contains(c);
    body.match_indices(&format!("{name}(")).filter(|(at, _)| !body[..*at].ends_with(word)).count()
}

#[test]
fn every_call_of_a_function_is_in_its_listing() {
    for fixture in ["native/code.x86_64.elf", "pascal/items.symtab.x86_64.elf", "pascal/shapes.x86_64.elf"] {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(fixture);
        let image = Image::load(&path).unwrap_or_default();
        assert!(!image.functions.is_empty(), "{fixture}");
        let (locations, runtime) = (crate::locations::locations(&image), RuntimeMap::detect(&image));
        let wrong: Vec<String> = image
            .functions
            .par_iter()
            .filter_map(|function| {
                let (_, text) = crate::c::c_one(&image, &locations, &runtime, function.start, None, None).ok()?;
                let body = text.split_once("\n */\n").map_or(text.as_str(), |(_, body)| body);
                let body = body.split_once('{').map_or("", |(_, body)| body);
                let code: Vec<&str> = body.lines().filter(|line| !line.trim_start().starts_with("/*")).collect();
                let code = code.join("\n");
                let lost: Vec<String> = calls(&image, function)
                    .into_iter()
                    .filter(|(name, count)| printed(&code, name) < *count)
                    .map(|(name, count)| format!("{name}: {count} calls, {} printed", printed(&code, &name)))
                    .collect();
                (!lost.is_empty()).then(|| format!("{:#x}: {}", function.start, lost.join(", ")))
            })
            .collect();
        assert!(wrong.is_empty(), "{fixture}: {} functions\n{}", wrong.len(), wrong[..wrong.len().min(10)].join("\n"));
    }
}
