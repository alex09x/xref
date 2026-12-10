/*
 * XRef — Control-flow shape and instruction-class sequence of one AArch64 function (#347)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! The arm64 side of [`super::shape::shape`]: blocks and edges from the branches
//! [`crate::arm64::decode`] reads, and an instruction class per word from its top ten bits
//! (the opcode group without registers or immediates) plus whether it touches memory.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use super::shape::{MAX_CLASSES, Shape};
use crate::arm64::decode::{Kind, decode};

fn class(word: u32, kind: Kind) -> u16 {
    let memory = matches!(kind, Kind::Memory { .. } | Kind::Literal { .. });
    (u16::try_from(word >> 22).unwrap_or(0) << 1) | u16::from(memory)
}

/// Shape of the A64 code `bytes` of `f`.
pub(super) fn shape(bytes: &[u8], f: &Range<u64>) -> Shape {
    let mut leaders = BTreeSet::from([f.start]);
    let mut out = Shape::default();
    let mut steps: Vec<(u64, Option<u64>, bool)> = Vec::new();
    let mut rest: BTreeMap<u16, usize> = BTreeMap::new();
    for (index, word) in bytes.as_chunks::<4>().0.iter().enumerate() {
        let ip = f.start + 4 * index as u64;
        let word = u32::from_le_bytes(*word);
        let kind = decode(word, ip);
        out.instructions += 1;
        if out.classes.len() < MAX_CLASSES {
            out.classes.push(class(word, kind));
        } else {
            *rest.entry(class(word, kind)).or_default() += 1;
        }
        let next = ip + 4;
        let inside = |t: u64| f.contains(&t).then_some(t);
        let (target, falls) = match kind {
            Kind::CondJump(t) => (inside(t), true),
            Kind::Jump(t) => (inside(t), false),
            Kind::Return | Kind::IndirectJump(_) => (None, false),
            _ => {
                steps.push((next, None, true));
                continue;
            }
        };
        leaders.insert(next);
        if let Some(t) = target {
            leaders.insert(t);
            out.back_edges += usize::from(t <= ip);
        }
        steps.push((next, target, falls));
    }
    leaders.retain(|l| f.contains(l));
    for &(next, target, falls) in &steps {
        let in_function = f.contains(&next);
        if in_function && !leaders.contains(&next) {
            continue;
        }
        out.edges += usize::from(target.is_some()) + usize::from(falls && in_function);
    }
    out.blocks = leaders.len();
    out.rest = rest.into_iter().collect();
    out
}
