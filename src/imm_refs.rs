/*
 * XRef — references to data by an absolute address held as an immediate operand (#406)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Non-PIE x86-64 code (Free Pascal, for one) passes the address of a constant as an immediate:
//! `mov rdi, 0x425018`. `refs` matches RIP-relative operands only, so this finds the immediates.
//! A Free Pascal string constant has a 24-byte header (code page, element size, reference count,
//! length) in front of its characters; an immediate pointing at the header counts for the text.

use crate::image::Image;
use crate::scan::{self, Hit, Query};

/// Bytes of a 64-bit Free Pascal string header in front of the characters.
const PASCAL_HEADER: u64 = 24;
/// A text found more often than this is not searched by immediates (each is a full code scan).
const MAX_TARGETS: usize = 64;

/// The addresses an immediate may name for text found at `at` with `units` characters: the text
/// itself and, when a Free Pascal header with that length precedes it, the header start.
pub fn text_targets(image: &Image, at: u64, units: usize) -> Vec<u64> {
    let mut targets = vec![at];
    if let Some(header) = at.checked_sub(PASCAL_HEADER)
        && image.read_u64(at - 8) == Some(units as u64)
    {
        targets.push(header);
    }
    targets
}

/// Whether `value` lies inside a mapped segment of the image (small constants do not).
fn mapped(image: &Image, value: u64) -> bool {
    image.segments.iter().any(|s| value >= s.va && value - s.va < s.size as u64)
}

/// Every x86-64 instruction whose immediate operand is one of `targets` (each mapped in the
/// image), with the matched address as its memory. 32-bit code already matches immediates through
/// [`scan::named_address`]; ARM64 code has no such immediates.
pub fn search(image: &Image, targets: &[u64]) -> Vec<Hit> {
    if image.metadata.arm64 || image.metadata.i386 {
        return Vec::new();
    }
    let mut targets: Vec<u64> = targets.iter().copied().filter(|&t| t != 0 && mapped(image, t)).collect();
    targets.sort_unstable();
    targets.dedup();
    if targets.len() > MAX_TARGETS {
        return Vec::new();
    }
    let mut hits: Vec<Hit> = targets
        .iter()
        .flat_map(|&value| {
            scan::search(image, &Query::Imm { value, store: false, cmp: false })
                .into_iter()
                .map(move |hit| Hit { memory: Some(value), ..hit })
        })
        .collect();
    hits.sort_by_key(|hit| hit.ip);
    hits.dedup_by_key(|hit| hit.ip);
    hits
}
