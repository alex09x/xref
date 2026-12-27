/*
 * XRef — random control flow runs the same as blocks and as the structured listing
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! `crate::cfg::structure` turns basic blocks into text. The test makes random blocks, reads the
//! text back into a program and runs both with the same answers to every condition: the
//! statements must run in the same order. A lost `return`, a `break` that is missing or an arm that
//! runs twice changes the order.

use std::fmt::Write as _;

use program::{from_blocks, from_text, mix, run};

use crate::cfg::{Block, Term, structure};

pub mod program;

/// A random program of `count` blocks.
fn blocks(seed: u64, count: u64) -> Vec<Block> {
    let mut state = seed;
    let mut pick = |below: u64| {
        state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        mix(state) % below
    };
    let at = |index: u64| 0x10 + index * 0x10;
    (0..count)
        .map(|index| {
            let mut stmts: Vec<String> = (0..pick(3))
                .map(|n| if pick(2) == 0 { format!("f{index}_{n}();") } else { format!("v{index}_{n} = 1;") })
                .collect();
            // Forward branches are the more frequent ones.
            let mut target = || if pick(4) == 0 { at(pick(count)) } else { at(index + 1 + pick(3)).min(at(count - 1)) };
            let targets: Vec<u64> = (0..5).map(|_| target()).collect();
            if pick(6) == 0 && index + 1 < count {
                // A try block that leaves to places outside of it.
                stmts.push("try {".to_owned());
                stmts.push(format!("  if (e{index} != 0) goto L_{:x};", targets[4]));
                stmts.push(format!("  f{index}_t();"));
                if pick(3) == 0 {
                    stmts.push(format!("  goto L_{:x};", targets[3]));
                }
                stmts.push("}".to_owned());
            }
            let cond = |target| Term::Cond { cond: format!("c{index} != 0"), neg: format!("c{index} == 0"), target };
            let term = match pick(12) {
                // A region inside a function has no `return` at its end.
                0..=5 if index + 1 == count => Term::Fall,
                _ if index + 1 == count => Term::Return(format!("return {index};")),
                0..=2 => Term::Fall,
                3..=4 => Term::Jump(targets[0]),
                5 => Term::Return(format!("return {index};")),
                6 if pick(2) == 0 => {
                    let arms = targets[..3 + usize::try_from(pick(3)).unwrap_or(0)].to_vec();
                    Term::Switch { idx: format!("i{index}"), base: 0x1000 + index, arms }
                }
                _ => cond(targets[0]),
            };
            Block { start: at(index), stmts, term }
        })
        .collect()
}

/// The first of the programs with `count` blocks that runs in another way as text.
fn differing(seeds: std::ops::Range<u64>, count: u64) -> (usize, Option<String>) {
    let mut wrong = 0;
    let mut first = None;
    for seed in seeds {
        let source = blocks(seed, count);
        let before = from_blocks(&source).unwrap_or_default();
        let lines = structure(blocks(seed, count));
        let after = from_text(&lines);
        let differs = match &after {
            Err(error) => Some(error.clone()),
            Ok(after) => (0..12).find_map(|answers| {
                let (expected, got) = (run(&before, answers), run(after, answers));
                let same = expected.0.iter().zip(&got.0).all(|(a, b)| a == b)
                    && (expected.0.len() == got.0.len() || !(expected.1 || got.1))
                    && expected.1 == got.1;
                (!same).then(|| format!("answers {answers}:\n{:?}\n{:?}", expected.0, got.0))
            }),
        };
        if let Some(error) = differs {
            wrong += 1;
            first.get_or_insert_with(|| {
                let shown: Vec<String> = source
                    .iter()
                    .map(|block| {
                        let term = match &block.term {
                            Term::Fall => "fall".to_owned(),
                            Term::Jump(to) => format!("jump {to:x}"),
                            Term::Cond { cond, target, .. } => format!("if {cond} jump {target:x}"),
                            Term::Switch { idx, arms, .. } => format!("switch {idx} {arms:x?}"),
                            Term::Return(text) => text.clone(),
                        };
                        format!("{:x}: {:?} {term}", block.start, block.stmts)
                    })
                    .collect();
                format!("seed {seed}, {count} blocks: {error}\n{}\n---\n{}", shown.join("\n"), lines.join("\n"))
            });
        }
    }
    (wrong, first)
}

#[test]
fn random_control_flow_runs_the_same_as_blocks_and_as_a_listing() {
    let mut report = String::new();
    // More and larger programs for a change of the structurer.
    let programs: u64 = std::env::var("XREF_TRACE_PROGRAMS").ok().and_then(|n| n.parse().ok()).unwrap_or(3000);
    let most: u64 = std::env::var("XREF_TRACE_BLOCKS").ok().and_then(|n| n.parse().ok()).unwrap_or(9);
    for count in 3..=most {
        let (wrong, first) = differing(0..programs, count);
        if let Some(first) = first {
            let _ = writeln!(report, "{wrong} of {programs} programs with {count} blocks differ\n{first}\n");
        }
    }
    assert!(report.is_empty(), "{report}");
}
