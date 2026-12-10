/*
 * XRef — Control-flow shape and instruction-class sequence of one function
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! The part of a function that survives monomorphization for another type: its block structure
//! and its sequence of instruction classes (mnemonic plus "touches memory"), with registers,
//! operand sizes and displacements left out.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use iced_x86::{FlowControl, Instruction, OpKind};

use crate::image::Image;
use crate::scan::decode;

/// Instruction classes compared in order at most; the rest of a longer function is compared as
/// counts per class.
pub(super) const MAX_CLASSES: usize = 1024;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Shape {
    /// Basic blocks (leaders: entry, in-function branch targets, instructions after a branch).
    pub blocks: usize,
    /// Edges between blocks inside the function.
    pub edges: usize,
    /// Branches to a lower address inside the function (loops).
    pub back_edges: usize,
    pub instructions: usize,
    /// One entry per instruction of the first [`MAX_CLASSES`]: mnemonic, low bit set when an
    /// operand is memory.
    pub classes: Vec<u16>,
    /// The instructions past those as `(class, count)`, in class order.
    pub rest: Vec<(u16, usize)>,
}

fn class(ins: &Instruction) -> u16 {
    let memory = (0..ins.op_count()).any(|i| ins.op_kind(i) == OpKind::Memory);
    let mnemonic = u16::try_from(ins.mnemonic() as u32).unwrap_or(u16::MAX >> 1);
    (mnemonic << 1) | u16::from(memory)
}

/// Shape of the code in `f`; an empty shape when its bytes are not mapped.
pub(super) fn shape(image: &Image, f: &Range<u64>) -> Shape {
    let Some(bytes) = image.code(f) else { return Shape::default() };
    if image.metadata.arm64 {
        return super::shape_arm64::shape(bytes, f);
    }
    let mut leaders = BTreeSet::from([f.start]);
    let mut out = Shape::default();
    // Per instruction: next address, in-function branch target, whether it falls through.
    let mut steps: Vec<(u64, Option<u64>, bool)> = Vec::new();
    let mut rest: BTreeMap<u16, usize> = BTreeMap::new();
    decode(bytes, f.start, |ins| {
        out.instructions += 1;
        if out.classes.len() < MAX_CLASSES {
            out.classes.push(class(ins));
        } else {
            *rest.entry(class(ins)).or_default() += 1;
        }
        let inside = |t: u64| f.contains(&t).then_some(t);
        let (target, falls) = match ins.flow_control() {
            FlowControl::ConditionalBranch => (inside(ins.near_branch_target()), true),
            FlowControl::UnconditionalBranch => (inside(ins.near_branch_target()), false),
            FlowControl::Return | FlowControl::IndirectBranch | FlowControl::Interrupt | FlowControl::Exception => {
                (None, false)
            }
            _ => {
                steps.push((ins.next_ip(), None, true));
                return;
            }
        };
        leaders.insert(ins.next_ip());
        if let Some(t) = target {
            leaders.insert(t);
            out.back_edges += usize::from(t <= ins.ip());
        }
        steps.push((ins.next_ip(), target, falls));
    });
    leaders.retain(|l| f.contains(l));
    // Each block ends at an instruction followed by a leader (or the end of the function); its
    // successors are its in-function branch target and, unless it never falls through, the next
    // block when that is inside the function.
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

fn count(n: usize) -> f64 {
    f64::from(u32::try_from(n).unwrap_or(u32::MAX))
}

/// `min / max` of two counts; 1 when both are zero.
pub(super) fn ratio(a: usize, b: usize) -> f64 {
    let (lo, hi) = (a.min(b), a.max(b));
    if hi == 0 {
        return 1.0;
    }
    count(lo) / count(hi)
}

/// How alike two control-flow graphs are by block, edge and loop counts, in 0..=1.
pub(super) fn cfg_similarity(a: &Shape, b: &Shape) -> f64 {
    (ratio(a.blocks, b.blocks) + ratio(a.edges, b.edges) + ratio(a.back_edges, b.back_edges)) / 3.0
}

/// Instructions of two rests that pair up by class, whatever their order.
fn shared_rest(a: &[(u16, usize)], b: &[(u16, usize)]) -> usize {
    let (mut i, mut j, mut shared) = (0, 0, 0);
    while let (Some(&(x, n)), Some(&(y, m))) = (a.get(i), b.get(j)) {
        match x.cmp(&y) {
            Ordering::Less => i += 1,
            Ordering::Greater => j += 1,
            Ordering::Equal => {
                shared += n.min(m);
                i += 1;
                j += 1;
            }
        }
    }
    shared
}

/// How alike the instruction sequences of two functions are, in 0..=1: twice the instructions
/// they have in common over the instructions of both. The first [`MAX_CLASSES`] of each match by
/// common subsequence; the ones past them match by class whatever their order, so a function
/// that stops before the other's rest matches none of it.
pub(super) fn sequence_similarity(a: &Shape, b: &Shape) -> f64 {
    if a.classes.is_empty() || b.classes.is_empty() {
        return 0.0;
    }
    let matched = common(&a.classes, &b.classes) + shared_rest(&a.rest, &b.rest);
    2.0 * count(matched) / count(a.instructions + b.instructions)
}

/// Length of the longest common subsequence of two class sequences.
fn common(a: &[u16], b: &[u16]) -> usize {
    if a == b {
        return a.len();
    }
    let mut previous = vec![0u16; b.len() + 1];
    let mut next = previous.clone();
    for x in a {
        for (j, y) in b.iter().enumerate() {
            next[j + 1] = if x == y { previous[j] + 1 } else { next[j].max(previous[j + 1]) };
        }
        std::mem::swap(&mut previous, &mut next);
    }
    usize::from(previous[b.len()])
}

#[cfg(test)]
mod tests {
    use super::{MAX_CLASSES, Shape, ratio, sequence_similarity, shape};
    use crate::image::{Image, Segment};

    fn image_of(code: &[u8]) -> Image {
        let mut data = code.to_vec();
        data.resize(0x100, 0xcc);
        Image {
            data,
            segments: vec![Segment { va: 0x1000, offset: 0, size: 0x100 }],
            functions: Vec::new(),
            pointers: Vec::new(),
            imports: Vec::new(),
            symbols: Vec::new(),
            metadata: crate::image_format::Metadata::default(),
        }
    }

    #[test]
    fn twins_shape_counts_fallthrough_into_a_branch_target_and_not_out_of_the_function() {
        // jz L; nop; L: ret: jz -> L, jz -> nop, nop -> L.
        let s = shape(&image_of(&[0x74, 0x01, 0x90, 0xc3]), &(0x1000..0x1004));
        assert_eq!((s.blocks, s.edges, s.back_edges), (3, 3, 0), "{s:?}");
        // L: nop; jz L as the last instruction: only the back edge stays inside.
        let s = shape(&image_of(&[0x90, 0x74, 0xfd]), &(0x1000..0x1003));
        assert_eq!((s.blocks, s.edges, s.back_edges), (1, 1, 1), "{s:?}");
    }

    /// A body of `instructions` whose first [`MAX_CLASSES`] have class 7 and the rest `tail`.
    fn of(instructions: usize, tail: u16) -> Shape {
        let past = instructions.saturating_sub(MAX_CLASSES);
        Shape {
            classes: vec![7; instructions.min(MAX_CLASSES)],
            rest: if past == 0 { Vec::new() } else { vec![(tail, past)] },
            instructions,
            ..Shape::default()
        }
    }

    #[test]
    fn twins_shape_counts_the_classes_past_the_compared_part() {
        // 1030 `nop`s and a `ret`: the first 1024 in order, then six `nop`s and the `ret` as counts.
        let mut image = image_of(&[]);
        image.data = vec![0x90; MAX_CLASSES + 6];
        image.data.push(0xc3);
        image.data.resize(0x1000, 0xcc);
        image.segments[0].size = 0x1000;
        let s = shape(&image, &(0x1000..0x1000 + 1031));
        assert_eq!((s.instructions, s.classes.len()), (1031, MAX_CLASSES));
        let mut counts: Vec<usize> = s.rest.iter().map(|&(_, n)| n).collect();
        counts.sort_unstable();
        assert_eq!(counts, [1, 6], "{:?}", s.rest);
    }

    #[test]
    fn twins_equal_lengths_with_another_rest_do_not_match_whole() {
        // The same first 1024 instructions of 4096, and nothing in common after them.
        assert!((sequence_similarity(&of(4096, 7), &of(4096, 9)) - 0.25).abs() < 1e-9);
        // Half of the rest in common: 1024 in order and 1536 of 3072 by class.
        let mixed = Shape { rest: vec![(7, 1536), (9, 1536)], ..of(4096, 7) };
        assert!((sequence_similarity(&of(4096, 7), &mixed) - 2560.0 / 4096.0).abs() < 1e-9);
        assert!((sequence_similarity(&mixed, &of(4096, 7)) - 2560.0 / 4096.0).abs() < 1e-9, "from either side");
    }

    #[test]
    fn twins_shape_has_no_edge_out_of_a_trap() {
        // jz L; ud2; L: ret: jz -> L and jz -> ud2; nothing leaves the ud2.
        let s = shape(&image_of(&[0x74, 0x02, 0x0f, 0x0b, 0xc3]), &(0x1000..0x1005));
        assert_eq!((s.blocks, s.edges, s.back_edges), (3, 2, 0), "{s:?}");
    }

    #[test]
    fn twins_a_longer_body_past_the_compared_part_lowers_the_sequence_score() {
        let whole = |a, b| sequence_similarity(&of(a, 7), &of(b, 7));
        assert!((whole(5000, 5000) - 1.0).abs() < 1e-9, "equal lengths past the cap still match");
        // 1024 in common of 1024 and 10240 instructions.
        assert!((whole(MAX_CLASSES, 10 * MAX_CLASSES) - 2.0 / 11.0).abs() < 1e-9);
        assert!((whole(10 * MAX_CLASSES, MAX_CLASSES) - 2.0 / 11.0).abs() < 1e-9, "from either side");
        // One body under the cap that is the start of the other: 512 in common of 512 and 2048.
        assert!((whole(512, 2048) - 0.4).abs() < 1e-9);
        // The same measure under the cap: 10 in common of 10 and 30.
        assert!((whole(10, 30) - 0.5).abs() < 1e-9);
    }

    #[test]
    fn twins_sequence_similarity_counts_the_common_subsequence() {
        let of = |classes: &[u16]| Shape { classes: classes.to_vec(), instructions: classes.len(), ..Shape::default() };
        let alike = |a: &[u16], b: &[u16]| sequence_similarity(&of(a), &of(b));
        assert!((alike(&[1, 2, 3, 4], &[1, 2, 3, 4]) - 1.0).abs() < 1e-9);
        assert!((alike(&[1, 2, 3, 4], &[1, 9, 3, 4]) - 0.75).abs() < 1e-9);
        assert!(alike(&[], &[1]).abs() < 1e-9);
        assert!((ratio(0, 0) - 1.0).abs() < 1e-9 && (ratio(2, 4) - 0.5).abs() < 1e-9);
    }
}
