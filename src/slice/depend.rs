/*
 * XRef Code — Label and goto dependencies in slices
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Which conditions and jumps decide whether a line runs: the control dependences of the listing,
//! with each jump taken for a condition that always holds (Ball and Horwitz, 1993). A slice that has
//! them all runs its lines as the whole function does.

use super::flow::Flow;

/// The next line that every way from each line to the end comes through.
fn always_later(edges: &[Vec<usize>]) -> Vec<usize> {
    let end = edges.len() - 1;
    let mut before = vec![Vec::new(); edges.len()];
    for (line, next) in edges.iter().enumerate() {
        for &to in next {
            before[to].push(line);
        }
    }
    // The lines in the order a walk from the end leaves them.
    let (mut order, mut seen) = (Vec::with_capacity(edges.len()), vec![false; edges.len()]);
    let mut open = vec![(end, 0)];
    seen[end] = true;
    while let Some((line, at)) = open.last_mut() {
        let from = before[*line].get(*at).copied();
        *at += 1;
        match from {
            Some(from) if !std::mem::replace(&mut seen[from], true) => open.push((from, 0)),
            Some(_) => {}
            None => {
                order.push(*line);
                open.pop();
            }
        }
    }
    let mut rank = vec![0; edges.len()];
    for (at, &line) in order.iter().enumerate() {
        rank[line] = at;
    }
    // Cooper, Harvey and Kennedy: a simple, fast dominance algorithm, from the end.
    let none = usize::MAX;
    let mut later = vec![none; edges.len()];
    later[end] = end;
    let mut changed = true;
    while changed {
        changed = false;
        for &line in order.iter().rev().filter(|&&line| line != end) {
            let known = edges[line].iter().copied().filter(|&to| later[to] != none);
            let meet = known.reduce(|mut a, mut b| {
                while a != b {
                    while rank[a] < rank[b] {
                        a = later[a];
                    }
                    while rank[b] < rank[a] {
                        b = later[b];
                    }
                }
                a
            });
            if let Some(meet) = meet.filter(|&meet| later[line] != meet) {
                later[line] = meet;
                changed = true;
            }
        }
    }
    later
}

/// For each line the conditions and jumps that decide whether it runs.
pub(super) fn deciding(flow: &Flow) -> Vec<Vec<usize>> {
    let end = flow.next.len() - 1;
    let edges: Vec<Vec<usize>> =
        flow.next.iter().zip(&flow.without).map(|(next, without)| [next.as_slice(), without].concat()).collect();
    let later = always_later(&edges);
    let mut deciding: Vec<Vec<usize>> = vec![Vec::new(); edges.len()];
    for (line, next) in edges.iter().enumerate().filter(|(_, next)| next.len() > 1) {
        for &to in next {
            let mut at = to;
            while at != later[line] && at != end && at < later.len() {
                if deciding[at].last() != Some(&line) {
                    deciding[at].push(line);
                }
                at = later[at];
            }
        }
    }
    deciding
}
